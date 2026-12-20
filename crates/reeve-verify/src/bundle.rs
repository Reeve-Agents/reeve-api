//! T-AG-809: the Auditor submission bundle.
//!
//! One version of a plan is sent to the Auditor as one bundle with four parts, always in the same
//! order:
//!
//! 1. the recipe (the plan: when it runs, who it reaches, what it may say),
//! 2. the compiled code,
//! 3. the tests, sorted by test id,
//! 4. the pinned tool manifest, sorted by tool id (T-CN-803).
//!
//! The same content always gives the same bytes, so the same SHA-256 (see [`crate::freeze`]). The
//! completeness check ([`Bundle::check`], [`Bundle::from_value`]) runs before the Auditor is started:
//! a missing part is named in plain words and nothing is audited.
//!
//! The recipe part is kept as plain JSON, because its shape depends on the case: a rent reminder, an
//! invoice, a bill, a subscription notice or a marketing post. [`Bundle::planting_copy`] reads it as
//! the [`plant::Recipe`] the defect planter works on. That type is still a stand-in for the general
//! recipe schema, so a recipe of another shape is reported as [`BundleError::RecipeShape`], not
//! guessed.
//!
//! The tool manifest may be empty (a plan that calls no tool), but it must be present.

use crate::plant;
use crate::sanitize::{check_auditor_payload, PayloadError};
use reeve_connectors::pinning::Manifest;
use reeve_receipts::{canonical_json, sha256_hex};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fmt;

/// The bundle layout version. A bundle with another number is refused.
pub const FORMAT: u64 = 1;

/// One part of the bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    Recipe,
    Code,
    Tests,
    Tools,
}

/// The parts in the order they always appear.
pub const SECTIONS: [Section; 4] = [
    Section::Recipe,
    Section::Code,
    Section::Tests,
    Section::Tools,
];

impl Section {
    /// The key in the bundle JSON.
    pub fn key(self) -> &'static str {
        match self {
            Section::Recipe => "recipe",
            Section::Code => "code",
            Section::Tests => "tests",
            Section::Tools => "tools",
        }
    }

    /// The words for the owner.
    pub fn owner_name(self) -> &'static str {
        match self {
            Section::Recipe => "the plan",
            Section::Code => "the program",
            Section::Tests => "the checks",
            Section::Tools => "the list of approved tools",
        }
    }
}

/// One test shipped with the version. The Auditor runs it against planted copies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestEntry {
    /// Unique inside the bundle. The bundle lists tests sorted by this.
    pub id: String,
    /// The business rule the test protects, in plain words.
    pub rule: String,
    pub input: Value,
    pub expect: Value,
}

/// The four parts of one version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    pub recipe: Value,
    pub code: String,
    pub tests: Vec<TestEntry>,
    pub tools: Manifest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BundleError {
    /// These parts are missing or empty, in canonical order.
    Incomplete(Vec<Section>),
    /// Two tests share one id.
    DuplicateTest(String),
    /// A test has no id or no rule.
    BadTest,
    /// The layout number is not [`FORMAT`], or the value is not an object.
    Format,
    /// The value has a part the layout does not know, or a part of the wrong type.
    Shape(String),
    /// A Builder-only field is inside the bundle.
    BuilderField(PayloadError),
    /// The bundle has no canonical form (for example a fractional number).
    Unhashable,
    /// The recipe is not the shape the defect planter reads.
    RecipeShape,
    /// A hash or id given with the bundle is not valid.
    Invalid(&'static str),
}

impl BundleError {
    /// The words for the owner. Technical detail stays in `Display`.
    pub fn owner_message(&self) -> String {
        match self {
            BundleError::Incomplete(missing) => {
                let names: Vec<&str> = missing.iter().map(|s| s.owner_name()).collect();
                format!(
                    "This version is not complete yet: it is missing {}. Reeve did not start the independent check.",
                    names.join(", ")
                )
            }
            BundleError::BuilderField(_) => {
                "This version holds the builder's private notes, so Reeve did not send it to the independent check."
                    .to_string()
            }
            _ => "Reeve could not prepare this version for the independent check, so it did not go ahead."
                .to_string(),
        }
    }
}

impl fmt::Display for BundleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BundleError::Incomplete(m) => {
                let keys: Vec<&str> = m.iter().map(|s| s.key()).collect();
                write!(f, "bundle is incomplete: {}", keys.join(", "))
            }
            BundleError::DuplicateTest(id) => write!(f, "two tests share the id {id}"),
            BundleError::BadTest => write!(f, "a test has no id or no rule"),
            BundleError::Format => write!(f, "bundle layout is not format {FORMAT}"),
            BundleError::Shape(why) => write!(f, "bundle shape is wrong: {why}"),
            BundleError::BuilderField(e) => write!(f, "{e}"),
            BundleError::Unhashable => write!(f, "bundle has no canonical form"),
            BundleError::RecipeShape => write!(f, "recipe is not the shape the planter reads"),
            BundleError::Invalid(why) => write!(f, "invalid input: {why}"),
        }
    }
}

impl std::error::Error for BundleError {}

fn recipe_is_empty(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::Object(m) => m.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::String(s) => s.trim().is_empty(),
        _ => false,
    }
}

impl Bundle {
    /// Completeness check: every part is there and usable. Run before the Auditor is started.
    pub fn check(&self) -> Result<(), BundleError> {
        let mut missing = Vec::new();
        if recipe_is_empty(&self.recipe) {
            missing.push(Section::Recipe);
        }
        if self.code.trim().is_empty() {
            missing.push(Section::Code);
        }
        if self.tests.is_empty() {
            missing.push(Section::Tests);
        }
        if !missing.is_empty() {
            return Err(BundleError::Incomplete(missing));
        }
        let mut seen = BTreeSet::new();
        for t in &self.tests {
            if t.id.trim().is_empty() || t.rule.trim().is_empty() {
                return Err(BundleError::BadTest);
            }
            if !seen.insert(t.id.as_str()) {
                return Err(BundleError::DuplicateTest(t.id.clone()));
            }
        }
        Ok(())
    }

    /// The bundle as one JSON value, parts in canonical order: tests sorted by id, pins sorted by
    /// tool id. The order the Builder listed them in does not change the result.
    pub fn to_value(&self) -> Value {
        let mut tests = self.tests.clone();
        tests.sort_by(|a, b| a.id.cmp(&b.id));
        let mut tools = self.tools.clone();
        tools.pins.sort_by(|a, b| a.id.cmp(&b.id));
        json!({
            "format": FORMAT,
            "recipe": self.recipe,
            "code": self.code,
            "tests": tests,
            "tools": tools,
        })
    }

    /// The same bundle with its lists in canonical order.
    pub fn canonical(&self) -> Bundle {
        let v = self.to_value();
        Bundle {
            recipe: v["recipe"].clone(),
            code: self.code.clone(),
            tests: serde_json::from_value(v["tests"].clone()).expect("tests round-trip"),
            tools: serde_json::from_value(v["tools"].clone()).expect("tools round-trip"),
        }
    }

    /// Hex SHA-256 of the canonical JSON. This is the version hash in receipts.
    pub fn hash(&self) -> Result<String, BundleError> {
        let bytes = canonical_json(&self.to_value()).map_err(|_| BundleError::Unhashable)?;
        Ok(sha256_hex(bytes.as_bytes()))
    }

    /// Read a bundle received as JSON. It names every missing part, refuses Builder-only fields,
    /// and runs [`Bundle::check`].
    pub fn from_value(v: &Value) -> Result<Bundle, BundleError> {
        let obj = v.as_object().ok_or(BundleError::Format)?;
        if obj.get("format").and_then(Value::as_u64) != Some(FORMAT) {
            return Err(BundleError::Format);
        }
        check_auditor_payload(v).map_err(BundleError::BuilderField)?;
        let missing: Vec<Section> = SECTIONS
            .iter()
            .copied()
            .filter(|s| obj.get(s.key()).is_none_or(Value::is_null))
            .collect();
        if !missing.is_empty() {
            return Err(BundleError::Incomplete(missing));
        }
        if let Some(extra) = obj
            .keys()
            .find(|k| *k != "format" && !SECTIONS.iter().any(|s| s.key() == k.as_str()))
        {
            return Err(BundleError::Shape(format!("unknown part {extra}")));
        }
        let mut parts = obj.clone();
        parts.remove("format");
        let bundle: Bundle = serde_json::from_value(Value::Object(parts))
            .map_err(|e| BundleError::Shape(e.to_string()))?;
        bundle.check()?;
        Ok(bundle)
    }

    /// The recipe as the copy the defect planter works on (T-VF-804).
    pub fn planting_copy(&self) -> Result<plant::Recipe, BundleError> {
        serde_json::from_value(self.recipe.clone()).map_err(|_| BundleError::RecipeShape)
    }
}
