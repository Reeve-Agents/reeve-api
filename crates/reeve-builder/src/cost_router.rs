//! Deterministic budget routing. Estimates and budget are caller supplied, not trusted pricing.
//! This library makes no calls and does not reserve budget or persist receipts.

/// A permitted route applies only to its declared request class.
#[derive(Debug, Clone)]
pub struct Route<'a> {
    pub name: &'a str,
    pub class: &'a str,
    /// Cost in minor currency units per unit of work; None means not measured.
    pub rate: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Selected,
    MissingBudget,
    NoRoute,
    UnknownRate,
    EstimateOverflow,
    OverBudget,
}

/// Receipt-ready data. Callers must persist it and reserve budget before starting work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub route: Option<String>,
    pub estimate: Option<u64>,
    pub remaining_budget: Option<u64>,
    pub reason: Reason,
}
impl Decision {
    /// Business-facing wording for a held request, in English and Indonesian.
    pub fn hold_text(&self) -> Option<(&'static str, &'static str)> {
        match self.reason {
            Reason::Selected => None,
            Reason::MissingBudget => Some((
                "Set a monthly budget before continuing.",
                "Tentukan anggaran bulanan sebelum melanjutkan.",
            )),
            Reason::NoRoute => Some((
                "No approved service is available for this request.",
                "Tidak ada layanan yang disetujui untuk permintaan ini.",
            )),
            Reason::UnknownRate | Reason::EstimateOverflow => Some((
                "The cost is not known, so this request is on hold.",
                "Biayanya belum diketahui, jadi permintaan ini ditahan.",
            )),
            Reason::OverBudget => Some((
                "The estimated cost exceeds the remaining budget.",
                "Perkiraan biaya melebihi sisa anggaran.",
            )),
        }
    }
}

/// Choose the cheapest matching permitted route; ties use the route name in byte order.
/// Any matching unknown rate or arithmetic overflow holds the whole request.
pub fn choose(class: &str, units: u64, budget: Option<u64>, routes: &[Route<'_>]) -> Decision {
    let mut decision = Decision {
        route: None,
        estimate: None,
        remaining_budget: budget,
        reason: Reason::MissingBudget,
    };
    let Some(cap) = budget else {
        return decision;
    };
    let mut best: Option<(&str, u64)> = None;
    for route in routes.iter().filter(|r| r.class == class) {
        let Some(rate) = route.rate else {
            decision.reason = Reason::UnknownRate;
            return decision;
        };
        let Some(cost) = rate.checked_mul(units) else {
            decision.reason = Reason::EstimateOverflow;
            return decision;
        };
        if best.is_none_or(|(name, old)| (cost, route.name) < (old, name)) {
            best = Some((route.name, cost));
        }
    }
    let Some((name, cost)) = best else {
        decision.reason = Reason::NoRoute;
        return decision;
    };
    decision.estimate = Some(cost);
    if cost > cap {
        decision.reason = Reason::OverBudget;
        return decision;
    }
    decision.route = Some(name.to_owned());
    decision.reason = Reason::Selected;
    decision
}
