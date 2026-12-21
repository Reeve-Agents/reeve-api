//! The neutral pack format (T-DP-920, F-DP-01, BP-11.2).
//!
//! A pack is the words an owner reads (what a thing is called, what states it can be in), the kinds
//! of rule card the engine may run, the apps and hosts it may reach, and the limits no card may
//! cross. This module only describes and checks that shape. It installs nothing: Reeve starts empty
//! (KEP-17), so there is no default pack, no preset business and no function that returns one. The
//! boarding house in [`crate::boarding_house`] is a worked example, not a preset.
//!
//! Every pack names its owner. A pack is checked for one owner and is refused if it names another
//! (nothing crosses from one owner to another). Packs arrive as plain data
//! (JSON), so every field is bounded and an unknown field is a refusal, not a surprise.
//!
//! Plain code only: no model, no network, no clock. All sample data is synthetic.

use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Longest id (pack, status, card type, app, bound field).
pub const MAX_ID: usize = 32;
/// Longest owner id.
pub const MAX_OWNER: usize = 40;
/// Longest label in either language.
pub const MAX_LABEL: usize = 60;
/// Most statuses in one pack.
pub const MAX_STATUSES: usize = 24;
/// Most card types in one pack.
pub const MAX_CARD_TYPES: usize = 32;
/// Most apps in one pack.
pub const MAX_APPS: usize = 16;
/// Most hosts in one pack.
pub const MAX_HOSTS: usize = 16;
/// Most bounds in one pack.
pub const MAX_BOUNDS: usize = 64;
/// Longest host name.
pub const MAX_HOST: usize = 80;
/// Most packs one owner may hold.
pub const MAX_PACKS_PER_OWNER: usize = 32;
/// Largest absolute value a bound may carry (whole rupiah, days, counts).
pub const MAX_BOUND_VALUE: i64 = 1_000_000_000_000;

/// One word in both owner languages.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Words {
    pub en: String,
    pub id: String,
}

/// How a status looks on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    Ok,
    Warn,
    Bad,
    Idle,
}

/// One state a thing can be in (paid, low stock, booked).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Status {
    pub id: String,
    pub label: Words,
    pub tone: Tone,
}

/// What a card type does in a rulebook.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardKind {
    /// Something Reeve does when a condition holds.
    Rule,
    /// A limit Reeve refuses to decide on its own.
    Constraint,
    /// A target Reeve reports against.
    Kpi,
}

/// One kind of rule card the engine understands.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardType {
    pub id: String,
    pub label: Words,
    pub kind: CardKind,
}

/// A number no card of this type may cross. At least one of `min` and `max` is set.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bound {
    pub card_type: String,
    pub field: String,
    #[serde(default)]
    pub min: Option<i64>,
    #[serde(default)]
    pub max: Option<i64>,
}

/// A pack as it arrives, before it is checked.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackDef {
    pub id: String,
    /// The owner this pack belongs to (a pseudonymous id, never a name).
    pub owner: String,
    /// What the pack is about (a room, an item, a table).
    pub entity: Words,
    pub statuses: Vec<Status>,
    pub card_types: Vec<CardType>,
    /// Apps the pack may reach.
    #[serde(default)]
    pub apps: Vec<String>,
    /// The only hosts the sandbox may reach for this pack.
    #[serde(default)]
    pub hosts: Vec<String>,
    #[serde(default)]
    pub bounds: Vec<Bound>,
}

/// Why a pack was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackError {
    /// The data is not a pack at all (wrong shape, unknown field, wrong type).
    Malformed,
    /// An id is empty, too long or has characters outside `a-z 0-9 _`.
    BadId { what: &'static str },
    /// The owner id is empty, too long or has characters outside `a-z 0-9 _ -`.
    BadOwner,
    /// The pack names a different owner than the one installing it.
    CrossOwner,
    /// A label is empty, too long or has control characters.
    BadLabel { what: &'static str },
    /// A list is empty where one is needed, or over its limit.
    BadCount { what: &'static str },
    /// The same id appears twice in one list.
    Duplicate { what: &'static str },
    /// A host is not a plain lower-case host name.
    BadHost,
    /// A bound names a card type the pack does not have.
    UnknownCardType,
    /// A bound has no limit, an inverted range or a number out of range.
    BadBound,
    /// This owner already holds a pack with this id.
    AlreadyInstalled,
    /// This owner already holds the most packs allowed.
    TooManyPacks,
}

impl PackError {
    /// A stable code for receipts and tests.
    pub fn code(&self) -> &'static str {
        match self {
            PackError::Malformed => "malformed",
            PackError::BadId { .. } => "bad_id",
            PackError::BadOwner => "bad_owner",
            PackError::CrossOwner => "cross_owner",
            PackError::BadLabel { .. } => "bad_label",
            PackError::BadCount { .. } => "bad_count",
            PackError::Duplicate { .. } => "duplicate",
            PackError::BadHost => "bad_host",
            PackError::UnknownCardType => "unknown_card_type",
            PackError::BadBound => "bad_bound",
            PackError::AlreadyInstalled => "already_installed",
            PackError::TooManyPacks => "too_many_packs",
        }
    }

    /// What the owner reads. Plain words, no technical terms, nothing copied from the pack.
    pub fn owner_message(&self) -> &'static str {
        match self {
            PackError::CrossOwner => {
                "This starting point belongs to someone else, so Reeve did not use it."
            }
            PackError::AlreadyInstalled => "You already have this starting point.",
            PackError::TooManyPacks => "You already have the most starting points Reeve can hold.",
            _ => "This starting point is not complete or not safe, so Reeve did not use it.",
        }
    }
}

/// A pack that passed every check, for one owner. It can only be made by [`validate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidPack {
    def: PackDef,
}

impl ValidPack {
    pub fn def(&self) -> &PackDef {
        &self.def
    }
    pub fn id(&self) -> &str {
        &self.def.id
    }
    pub fn owner(&self) -> &str {
        &self.def.owner
    }
    pub fn has_card_type(&self, id: &str) -> bool {
        self.def.card_types.iter().any(|c| c.id == id)
    }
    /// The bound for a card type and field, if the pack sets one.
    pub fn bound(&self, card_type: &str, field: &str) -> Option<&Bound> {
        self.def
            .bounds
            .iter()
            .find(|b| b.card_type == card_type && b.field == field)
    }
    /// True when `value` is inside the pack's bound for this card field (no bound: allowed here;
    /// the engine's own limits still apply).
    pub fn within_bound(&self, card_type: &str, field: &str, value: i64) -> bool {
        match self.bound(card_type, field) {
            None => true,
            Some(b) => b.min.is_none_or(|m| value >= m) && b.max.is_none_or(|m| value <= m),
        }
    }
}

fn plain_id(s: &str, allow_dash: bool, max: usize) -> bool {
    let mut chars = s.chars();
    let first_ok = chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || (allow_dash && c.is_ascii_digit()));
    first_ok
        && s.len() <= max
        && s.chars().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || (allow_dash && c == '-')
        })
}

fn id_ok(s: &str) -> bool {
    plain_id(s, false, MAX_ID)
}

fn label_ok(s: &str) -> bool {
    let t = s.trim();
    !t.is_empty() && t == s && s.chars().count() <= MAX_LABEL && !s.chars().any(char::is_control)
}

fn words_ok(w: &Words, what: &'static str) -> Result<(), PackError> {
    if label_ok(&w.en) && label_ok(&w.id) {
        Ok(())
    } else {
        Err(PackError::BadLabel { what })
    }
}

fn host_ok(h: &str) -> bool {
    if h.is_empty() || h.len() > MAX_HOST || !h.contains('.') {
        return false;
    }
    let labels: Vec<&str> = h.split('.').collect();
    let well_formed = labels.iter().all(|l| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    });
    // An all-number last part means an address, not a name; a pack may not reach raw addresses.
    let last = labels.last().copied().unwrap_or("");
    well_formed && !last.chars().all(|c| c.is_ascii_digit()) && h != "localhost"
}

fn unique<'a>(items: impl Iterator<Item = &'a str>, what: &'static str) -> Result<(), PackError> {
    let mut seen = BTreeSet::new();
    for i in items {
        if !seen.insert(i) {
            return Err(PackError::Duplicate { what });
        }
    }
    Ok(())
}

/// Read a pack from plain data. Unknown fields, wrong types and missing fields are all `Malformed`.
pub fn parse(value: &Value) -> Result<PackDef, PackError> {
    PackDef::deserialize(value).map_err(|_| PackError::Malformed)
}

/// Check a pack for `owner`. The pack must name that same owner.
pub fn validate(def: PackDef, owner: &str) -> Result<ValidPack, PackError> {
    if !plain_id(owner, true, MAX_OWNER) {
        return Err(PackError::BadOwner);
    }
    if !plain_id(&def.owner, true, MAX_OWNER) {
        return Err(PackError::BadOwner);
    }
    if def.owner != owner {
        return Err(PackError::CrossOwner);
    }
    if !id_ok(&def.id) {
        return Err(PackError::BadId { what: "pack" });
    }
    words_ok(&def.entity, "entity")?;

    if def.statuses.is_empty() || def.statuses.len() > MAX_STATUSES {
        return Err(PackError::BadCount { what: "statuses" });
    }
    for s in &def.statuses {
        if !id_ok(&s.id) {
            return Err(PackError::BadId { what: "status" });
        }
        words_ok(&s.label, "status")?;
    }
    unique(def.statuses.iter().map(|s| s.id.as_str()), "statuses")?;

    if def.card_types.is_empty() || def.card_types.len() > MAX_CARD_TYPES {
        return Err(PackError::BadCount { what: "card_types" });
    }
    for c in &def.card_types {
        if !id_ok(&c.id) {
            return Err(PackError::BadId { what: "card_type" });
        }
        words_ok(&c.label, "card_type")?;
    }
    unique(def.card_types.iter().map(|c| c.id.as_str()), "card_types")?;

    if def.apps.len() > MAX_APPS {
        return Err(PackError::BadCount { what: "apps" });
    }
    if def.apps.iter().any(|a| !id_ok(a)) {
        return Err(PackError::BadId { what: "app" });
    }
    unique(def.apps.iter().map(String::as_str), "apps")?;

    if def.hosts.len() > MAX_HOSTS {
        return Err(PackError::BadCount { what: "hosts" });
    }
    if def.hosts.iter().any(|h| !host_ok(h)) {
        return Err(PackError::BadHost);
    }
    unique(def.hosts.iter().map(String::as_str), "hosts")?;

    if def.bounds.len() > MAX_BOUNDS {
        return Err(PackError::BadCount { what: "bounds" });
    }
    let cards: BTreeSet<&str> = def.card_types.iter().map(|c| c.id.as_str()).collect();
    let mut seen = BTreeSet::new();
    for b in &def.bounds {
        if !id_ok(&b.field) {
            return Err(PackError::BadId {
                what: "bound_field",
            });
        }
        if !cards.contains(b.card_type.as_str()) {
            return Err(PackError::UnknownCardType);
        }
        let in_range = |v: i64| (-MAX_BOUND_VALUE..=MAX_BOUND_VALUE).contains(&v);
        let ok = (b.min.is_some() || b.max.is_some())
            && b.min.is_none_or(in_range)
            && b.max.is_none_or(in_range)
            && match (b.min, b.max) {
                (Some(lo), Some(hi)) => lo <= hi,
                _ => true,
            };
        if !ok {
            return Err(PackError::BadBound);
        }
        if !seen.insert((b.card_type.as_str(), b.field.as_str())) {
            return Err(PackError::Duplicate { what: "bounds" });
        }
    }
    Ok(ValidPack { def })
}

/// Which pack a rulebook belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Claim {
    /// Exactly one pack knows every card type in the rulebook.
    One(String),
    /// No pack knows them all (or the rulebook is empty): show the generic view.
    None,
    /// More than one pack claims it: pick none and ask the owner.
    Several(Vec<String>),
}

/// The packs one Reeve holds, per owner. A new registry is empty and stays empty until an owner
/// installs a pack on purpose.
#[derive(Debug, Default)]
pub struct Registry {
    by_owner: BTreeMap<String, BTreeMap<String, ValidPack>>,
}

impl Registry {
    /// An empty registry: Reeve starts empty (KEP-17).
    pub fn new() -> Self {
        Registry::default()
    }

    /// How many packs are installed across all owners.
    pub fn len(&self) -> usize {
        self.by_owner.values().map(BTreeMap::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Check and install one pack for `owner`. On any refusal nothing changes.
    pub fn install(&mut self, owner: &str, def: PackDef) -> Result<(), PackError> {
        let pack = validate(def, owner)?;
        let mine = self.by_owner.entry(owner.to_string()).or_default();
        if mine.contains_key(pack.id()) {
            return Err(PackError::AlreadyInstalled);
        }
        if mine.len() >= MAX_PACKS_PER_OWNER {
            return Err(PackError::TooManyPacks);
        }
        mine.insert(pack.id().to_string(), pack);
        Ok(())
    }

    /// One pack of one owner. Another owner's pack is never returned.
    pub fn get(&self, owner: &str, id: &str) -> Option<&ValidPack> {
        self.by_owner.get(owner)?.get(id)
    }

    /// The ids of one owner's packs, sorted.
    pub fn ids(&self, owner: &str) -> Vec<&str> {
        self.by_owner
            .get(owner)
            .map(|m| m.keys().map(String::as_str).collect())
            .unwrap_or_default()
    }

    /// F-DP-01 failure cases 1 and 2: which of this owner's packs knows every card type used.
    pub fn claim(&self, owner: &str, card_types: &[&str]) -> Claim {
        if card_types.is_empty() {
            return Claim::None;
        }
        let Some(mine) = self.by_owner.get(owner) else {
            return Claim::None;
        };
        let hits: Vec<String> = mine
            .values()
            .filter(|p| card_types.iter().all(|c| p.has_card_type(c)))
            .map(|p| p.id().to_string())
            .collect();
        match hits.len() {
            0 => Claim::None,
            1 => Claim::One(hits.into_iter().next().unwrap_or_default()),
            _ => Claim::Several(hits),
        }
    }
}
