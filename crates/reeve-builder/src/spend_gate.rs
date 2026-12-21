//! T-CT-901: price check and spend limit in one step, before any paid model call.
//!
//! [`route_and_reserve`] asks the cost router (T-AG-900) for the cheapest permitted route that fits
//! what is left of the month, then reserves that amount ([`reeve_control::spend_limit::reserve`]).
//! Only `Ok` lets the caller make the call. Every other answer is a hold with a plain card for the
//! owner, and nothing was reserved or spent. The reservation is the last word: if two callers pick
//! the same last rupiah, the second one is held.
//!
//! Library only: no model call, no network, no clock of its own.

use crate::cost_router::{choose, Reason, Route};
use reeve_control::spend_limit::{self, budget, record_hold, Hold, HoldReason, Reserved};
use reeve_receipts::{Ledger, PiiScanner, Store};

/// A paid call that may start: which route and what was reserved for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cleared {
    pub route: String,
    pub reservation: Reserved,
}

/// Pick a route for `units` of work in `class` and reserve its estimated cost.
///
/// Fails closed: an unreadable ledger or month, an unknown price, no route and a cost above what is
/// left all return a [`Hold`].
pub fn route_and_reserve<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    call_id: &str,
    class: &str,
    units: u64,
    routes: &[Route<'_>],
) -> Result<Cleared, Hold> {
    let Some(b) = budget(ledger, now) else {
        // Let the reservation step report why (paused, unreadable, bad clock).
        return Err(spend_limit::reserve(ledger, scanner, now, call_id, None)
            .err()
            .unwrap_or(Hold {
                reason: HoldReason::Unreadable,
                remaining: None,
            }));
    };
    let decision = choose(class, units, Some(b.remaining()), routes);
    match (decision.reason, decision.route, decision.estimate) {
        (Reason::Selected, Some(route), Some(estimate)) => {
            spend_limit::reserve(ledger, scanner, now, call_id, Some(estimate))
                .map(|reservation| Cleared { route, reservation })
        }
        (Reason::OverBudget | Reason::MissingBudget, _, _) => Err(record_hold(
            ledger,
            scanner,
            now,
            call_id,
            HoldReason::CapReached,
        )),
        _ => Err(record_hold(
            ledger,
            scanner,
            now,
            call_id,
            HoldReason::UnknownPrice,
        )),
    }
}
