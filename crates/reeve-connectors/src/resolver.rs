//! Resolve the connector actions of a recipe and estimate its cost in rupiah (T-CN-800, BP-11.2.3).
//!
//! Before the build starts, every step is laid out with the one narrow action it needs (or none),
//! and whether code or a model does the work. Code comes first: a model may only write words, and
//! code decides amounts, dates and who gets a message. The result is the recipe manifest: the exact
//! action list, the pins for those actions (T-CN-803) and one rupiah estimate per run. A recipe made
//! only of code steps costs Rp0.

use crate::mock_registry::{bind_step, tool, BindError, Binding, Mode};
use crate::pinning::{pin_tools, Manifest, PinError};
use reeve_workflow::copy::Locale;

/// Who does the work in a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Work {
    /// Plain code. Costs Rp0.
    Code,
    /// A model writes words only (a friendly message). `cost_rp` is the estimate per run.
    ModelWords { cost_rp: u64 },
    /// A model would decide an amount, a date or a recipient. Refused: code decides those.
    ModelDecision { cost_rp: u64 },
}

impl Work {
    pub fn cost_rp(self) -> u64 {
        match self {
            Work::Code => 0,
            Work::ModelWords { cost_rp } | Work::ModelDecision { cost_rp } => cost_rp,
        }
    }
}

/// The app action a step asks for: what it wants and what permission it asks for.
#[derive(Debug, Clone, Copy)]
pub struct ActionWish<'a> {
    pub mode: Mode,
    pub tool_ids: &'a [&'a str],
    pub scopes: &'a [&'a str],
}

/// One step as the Builder lays it out.
#[derive(Debug, Clone, Copy)]
pub struct StepWish<'a> {
    pub name: &'a str,
    /// `None` for a step that touches no app (for example "Ask before sending").
    pub action: Option<ActionWish<'a>>,
    pub work: Work,
}

/// A step after resolving.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedStep {
    pub name: String,
    pub binding: Option<Binding>,
    pub work: Work,
}

/// What the owner and the Auditor see before the build: narrow actions, pins and the cost.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipeManifest {
    pub steps: Vec<ResolvedStep>,
    /// Pins for exactly the actions the recipe uses.
    pub pins: Manifest,
    /// Estimated cost of one run, in whole rupiah.
    pub estimate_rp: u64,
}

impl RecipeManifest {
    /// Tool ids the recipe uses, in step order, each once.
    pub fn actions(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for b in self.steps.iter().filter_map(|s| s.binding.as_ref()) {
            if !out.contains(&b.tool_id.as_str()) {
                out.push(&b.tool_id);
            }
        }
        out
    }

    /// How many steps are plain code (Rp0).
    pub fn code_steps(&self) -> usize {
        self.steps.iter().filter(|s| s.work == Work::Code).count()
    }

    /// True when one run is within the cap, in whole rupiah.
    pub fn within(&self, cap_rp: u64) -> bool {
        self.estimate_rp <= cap_rp
    }
}

/// Why the recipe could not be resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolveError {
    NoSteps,
    /// A step asked for a wildcard, an unapproved tool or the wrong kind of action.
    Bind {
        step: String,
        error: BindError,
    },
    /// A model was given a decision that code must make.
    ModelDecides {
        step: String,
    },
    Pin(PinError),
}

impl ResolveError {
    /// One plain sentence for the owner.
    pub fn owner_message(&self) -> &'static str {
        match self {
            ResolveError::NoSteps => "This automation has no steps yet.",
            ResolveError::Bind { error, .. } => error.owner_message(),
            ResolveError::ModelDecides { .. } => "A step lets the AI decide an amount, a date or who gets a message. Reeve decides those with exact rules.",
            ResolveError::Pin(_) => "Reeve could not lock the list of app actions for this automation.",
        }
    }
}

/// Resolve every step to its narrow action, pin those actions and add up the estimate.
pub fn resolve_recipe(steps: &[StepWish<'_>]) -> Result<RecipeManifest, ResolveError> {
    if steps.is_empty() {
        return Err(ResolveError::NoSteps);
    }
    let mut resolved = Vec::new();
    let mut estimate_rp: u64 = 0;
    for s in steps {
        if matches!(s.work, Work::ModelDecision { .. }) {
            return Err(ResolveError::ModelDecides {
                step: s.name.to_string(),
            });
        }
        let binding = match s.action {
            None => None,
            Some(a) => Some(bind_step(a.mode, a.tool_ids, a.scopes).map_err(|error| {
                ResolveError::Bind {
                    step: s.name.to_string(),
                    error,
                }
            })?),
        };
        estimate_rp = estimate_rp.saturating_add(s.work.cost_rp());
        resolved.push(ResolvedStep {
            name: s.name.to_string(),
            binding,
            work: s.work,
        });
    }
    let mut used = Vec::new();
    for b in resolved.iter().filter_map(|s| s.binding.as_ref()) {
        if let Some(t) = tool(&b.tool_id) {
            if !used.iter().any(|u: &crate::ToolSpec| u.id == t.id) {
                used.push(t);
            }
        }
    }
    let pins = pin_tools(&used).map_err(ResolveError::Pin)?;
    Ok(RecipeManifest {
        steps: resolved,
        pins,
        estimate_rp,
    })
}

/// Whole rupiah with dots, like `Rp1.250`.
fn rupiah(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    format!("Rp{out}")
}

/// The cost line the owner reads: "free" when Rp0, else the estimate per run.
pub fn cost_line(estimate_rp: u64, locale: Locale) -> String {
    match (estimate_rp, locale) {
        (0, Locale::En) => "Cost per run: free (Rp0)".to_string(),
        (0, Locale::Id) => "Biaya per jalan: gratis (Rp0)".to_string(),
        (n, Locale::En) => format!("Cost per run: about {}", rupiah(n)),
        (n, Locale::Id) => format!("Biaya per jalan: sekitar {}", rupiah(n)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock_registry::{READ_TOOL, WRITE_TOOL};
    use reeve_workflow::copy::contains_jargon;

    fn read() -> ActionWish<'static> {
        ActionWish {
            mode: Mode::Read,
            tool_ids: &[READ_TOOL],
            scopes: &[],
        }
    }
    fn write() -> ActionWish<'static> {
        ActionWish {
            mode: Mode::Write,
            tool_ids: &[WRITE_TOOL],
            scopes: &[],
        }
    }
    fn step(
        name: &'static str,
        action: Option<ActionWish<'static>>,
        work: Work,
    ) -> StepWish<'static> {
        StepWish { name, action, work }
    }

    fn reminder_recipe(words: Work) -> Vec<StepWish<'static>> {
        vec![
            step("Check unpaid", Some(read()), Work::Code),
            step("Prepare reminder", None, words),
            step("Ask before sending", None, Work::Code),
            step("Send reminder", Some(write()), Work::Code),
        ]
    }

    #[test]
    fn a_code_only_recipe_lists_two_narrow_actions_and_costs_rp0() {
        let m = resolve_recipe(&reminder_recipe(Work::Code)).unwrap();
        assert_eq!(m.actions(), vec![READ_TOOL, WRITE_TOOL]);
        assert_eq!(m.estimate_rp, 0);
        assert_eq!(m.code_steps(), 4);
        assert_eq!(m.pins.pins.len(), 2);
        assert_eq!(
            cost_line(m.estimate_rp, Locale::En),
            "Cost per run: free (Rp0)"
        );
    }

    #[test]
    fn model_words_add_to_the_estimate_and_code_steps_stay_free() {
        let m = resolve_recipe(&reminder_recipe(Work::ModelWords { cost_rp: 1_250 })).unwrap();
        assert_eq!(m.estimate_rp, 1_250);
        assert_eq!(m.code_steps(), 3);
        assert!(m.within(2_000) && !m.within(1_000));
        assert_eq!(
            cost_line(m.estimate_rp, Locale::Id),
            "Biaya per jalan: sekitar Rp1.250"
        );
    }

    #[test]
    fn a_model_deciding_amounts_or_dates_is_refused() {
        let r = resolve_recipe(&reminder_recipe(Work::ModelDecision { cost_rp: 500 }));
        assert!(matches!(r, Err(ResolveError::ModelDecides { .. })));
    }

    #[test]
    fn a_broad_or_wrong_action_is_refused_with_the_step_name() {
        let wild = ActionWish {
            mode: Mode::Write,
            tool_ids: &["mock_chat.*"],
            scopes: &[],
        };
        let swapped = ActionWish {
            mode: Mode::Read,
            tool_ids: &[WRITE_TOOL],
            scopes: &[],
        };
        for bad in [wild, swapped] {
            let r = resolve_recipe(&[step("Send reminder", Some(bad), Work::Code)]);
            match r {
                Err(ResolveError::Bind { step, .. }) => assert_eq!(step, "Send reminder"),
                other => panic!("expected a bind refusal, got {other:?}"),
            }
        }
    }

    #[test]
    fn an_empty_recipe_is_refused_and_a_step_without_an_app_binds_nothing() {
        assert_eq!(resolve_recipe(&[]), Err(ResolveError::NoSteps));
        let m = resolve_recipe(&[step("Ask before sending", None, Work::Code)]).unwrap();
        assert!(m.actions().is_empty() && m.pins.pins.is_empty());
    }

    #[test]
    fn owner_text_is_plain() {
        let errors = [
            ResolveError::NoSteps,
            ResolveError::ModelDecides { step: "x".into() },
            ResolveError::Pin(PinError::Schema("x".into())),
        ];
        for e in errors {
            assert_eq!(contains_jargon(e.owner_message()), None);
        }
        for l in [Locale::En, Locale::Id] {
            assert_eq!(contains_jargon(&cost_line(1_250, l)), None);
        }
    }
}
