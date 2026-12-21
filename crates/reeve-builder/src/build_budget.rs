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

/// Inputs needed to check and record one build step against the monthly AI budget.
#[derive(Debug, Clone, Copy)]
pub struct BudgetCall<'a> {
    pub call_id: &'a str,
    pub now: Option<u64>,
    pub routes: &'a [Route<'a>],
    pub lang: Lang,
}

/// Plain owner-facing stop when a build step cannot start under the monthly AI budget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldNotice {
    pub hold: Hold,
    /// Decision card in the caller's language when the owner can act on the hold (cap or price).
    pub card: Option<HoldCard>,
    pub en: String,
    pub id: String,
}

impl HeldNotice {
    /// Plain message for the owner in `lang`. Never crashes, even when spend data is missing.
    pub fn owner_message(&self, lang: Lang) -> &str {
        match lang {
            Lang::English => &self.en,
            Lang::Indonesian => &self.id,
        }
    }
}

/// Plain English or Indonesian explanation for a held build step, never crashing on missing data.
pub fn hold_message(hold: &Hold, budget_now: Option<&Budget>, lang: Lang) -> String {
    if let Some(c) = hold_card(hold, budget_now, lang) {
        return format!("{} {}", c.question, c.detail);
    }
    match (hold.reason, lang) {
        (HoldReason::CapReached, Lang::English) => {
            "The monthly AI budget is used up. Nothing was spent.".into()
        }
        (HoldReason::CapReached, Lang::Indonesian) => {
            "Anggaran AI bulan ini sudah habis. Tidak ada uang yang terpakai.".into()
        }
        (HoldReason::Paused, Lang::English) => {
            "Reeve is paused right now, so this build step did not start. Nothing was spent."
                .into()
        }
        (HoldReason::Paused, Lang::Indonesian) => {
            "Reeve sedang dijeda saat ini, jadi langkah pembuatan ini belum dimulai. Tidak ada uang yang terpakai."
                .into()
        }
        (HoldReason::Unreadable, Lang::English) => {
            "Reeve cannot read the monthly budget records right now, so this work is on hold. Nothing was spent."
                .into()
        }
        (HoldReason::Unreadable, Lang::Indonesian) => {
            "Reeve tidak bisa membaca catatan anggaran bulanan saat ini, jadi pekerjaan ini ditahan. Tidak ada uang yang terpakai."
                .into()
        }
        (HoldReason::BadRequest, Lang::English) => {
            "Reeve is missing the time or step details to check the monthly budget, so this work is on hold. Nothing was spent."
                .into()
        }
        (HoldReason::BadRequest, Lang::Indonesian) => {
            "Reeve belum punya waktu atau detail langkah untuk memeriksa anggaran bulanan, jadi pekerjaan ini ditahan. Tidak ada uang yang terpakai."
                .into()
        }
        (HoldReason::DuplicateCall, Lang::English) => {
            "This build step was already checked, so it will not run again. Nothing new was spent."
                .into()
        }
        (HoldReason::DuplicateCall, Lang::Indonesian) => {
            "Langkah pembuatan ini sudah diperiksa sebelumnya, jadi tidak dijalankan lagi. Tidak ada biaya baru."
                .into()
        }
        (HoldReason::UnknownPrice, Lang::English) => {
            "Reeve does not know what this work costs, so it is on hold. Nothing was spent.".into()
        }
        (HoldReason::UnknownPrice, Lang::Indonesian) => {
            "Reeve belum tahu biaya pekerjaan ini, jadi ditahan. Tidak ada uang yang terpakai."
                .into()
        }
    }
}

/// Build a [`HeldNotice`] with both English and Indonesian plain messages and an optional card.
pub fn held_notice<S: Store>(
    ledger: &Ledger<S>,
    now: Option<u64>,
    hold: Hold,
    lang: Lang,
) -> HeldNotice {
    let budget_now = budget(ledger, now);
    let card = hold_card(&hold, budget_now.as_ref(), lang);
    let en = hold_message(&hold, budget_now.as_ref(), Lang::English);
    let id = hold_message(&hold, budget_now.as_ref(), Lang::Indonesian);
    HeldNotice { hold, card, en, id }
}

/// One plain line about this month's build money, or `None` when it cannot be read.
pub fn status<S: Store>(ledger: &Ledger<S>, now: Option<u64>, lang: Lang) -> Option<String> {
    budget(ledger, now).map(|b| status_line(&b, lang))
}
