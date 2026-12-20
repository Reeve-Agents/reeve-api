//! T-WF-809: freezing a version.
//!
//! A [`Draft`] can change. Freezing it checks the bundle is complete and free of Builder-only
//! fields, writes it in canonical form and takes its SHA-256 ([`Bundle::hash`]). The result,
//! [`Frozen`], has no way to change: its fields are private and nothing hands out a mutable bundle.
//! A frozen version read back from text ([`Frozen::from_json`]) is hashed again, so one changed
//! byte is refused.
//!
//! T-WF-808: a draft also carries the test and simulation results of running that exact bundle
//! ([`Attachments`]). Freezing is refused when they are missing, empty, failing, undated or about a
//! different bundle. The results are kept beside the hash, not inside the hashed bundle, and they
//! are checked again when a frozen version is read back.
//!
//! An edit after freezing never changes the version. [`VersionStore::update`] always refuses and
//! says to start a new draft; [`VersionStore::new_draft`] copies a frozen version into a draft that
//! remembers its parent. Old versions stay readable.

use crate::attachments::{AttachmentError, Attachments};
use crate::bundle::{Bundle, BundleError};
use crate::sanitize::check_auditor_payload;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fmt;

/// A version that can still change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub bundle: Bundle,
    /// The frozen version this draft started from, if any.
    pub parent: Option<String>,
    /// Results of running this bundle. Without them the draft cannot be frozen.
    pub attachments: Option<Attachments>,
}

impl Draft {
    pub fn new(bundle: Bundle) -> Draft {
        Draft {
            bundle,
            parent: None,
            attachments: None,
        }
    }

    /// Attach test and simulation results. They replace any earlier ones.
    pub fn attach(&mut self, attachments: Attachments) {
        self.attachments = Some(attachments);
    }

    /// Hash of the bundle as it would be frozen: the value attachments must carry.
    pub fn bundle_hash(&self) -> Result<String, BundleError> {
        self.bundle.canonical().hash()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FreezeError {
    /// The bundle is not ready to freeze.
    Bundle(BundleError),
    /// The version is frozen. Start a new draft instead.
    Frozen,
    /// The frozen text does not match its hash: something changed after freezing.
    HashMismatch { expected: String, actual: String },
    /// The test and simulation results are missing or not good enough to freeze.
    Attachments(AttachmentError),
    /// The frozen text is not readable.
    Unreadable,
    /// No version has this hash.
    Unknown,
}

impl FreezeError {
    /// The words for the owner.
    pub fn owner_message(&self) -> String {
        match self {
            FreezeError::Bundle(e) => e.owner_message(),
            FreezeError::Attachments(e) => e.owner_message(),
            FreezeError::Frozen => {
                "This version is locked because it was sent for checking. Start a new draft to change it."
                    .to_string()
            }
            FreezeError::HashMismatch { .. } | FreezeError::Unreadable => {
                "This version does not match what was locked. Reeve refused to use it.".to_string()
            }
            FreezeError::Unknown => "Reeve has no version with this fingerprint.".to_string(),
        }
    }
}

impl fmt::Display for FreezeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FreezeError::Bundle(e) => write!(f, "{e}"),
            FreezeError::Attachments(e) => write!(f, "attachments refused: {e}"),
            FreezeError::Frozen => write!(f, "version is frozen; make a new draft"),
            FreezeError::HashMismatch { expected, actual } => {
                write!(f, "frozen hash {expected} does not match content {actual}")
            }
            FreezeError::Unreadable => write!(f, "frozen text is unreadable"),
            FreezeError::Unknown => write!(f, "no version with this hash"),
        }
    }
}

impl std::error::Error for FreezeError {}

impl From<BundleError> for FreezeError {
    fn from(e: BundleError) -> FreezeError {
        FreezeError::Bundle(e)
    }
}

impl From<AttachmentError> for FreezeError {
    fn from(e: AttachmentError) -> FreezeError {
        FreezeError::Attachments(e)
    }
}

/// A version that cannot change, with the hash it was frozen under and the results that let it
/// freeze.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frozen {
    bundle: Bundle,
    hash: String,
    parent: Option<String>,
    attachments: Attachments,
}

impl Frozen {
    /// Freeze a draft. Refused when the bundle is incomplete or holds a Builder-only field, and
    /// when the attached test and simulation results are missing, failing, undated or about
    /// another bundle.
    pub fn freeze(draft: &Draft) -> Result<Frozen, FreezeError> {
        draft.bundle.check()?;
        check_auditor_payload(&draft.bundle.to_value())
            .map_err(|e| FreezeError::Bundle(BundleError::BuilderField(e)))?;
        let bundle = draft.bundle.canonical();
        let hash = bundle.hash()?;
        let attachments = draft.attachments.clone().ok_or(AttachmentError::Missing)?;
        attachments.check(&hash)?;
        Ok(Frozen {
            bundle,
            hash,
            parent: draft.parent.clone(),
            attachments,
        })
    }

    /// The test and simulation results this version was frozen with.
    pub fn attachments(&self) -> &Attachments {
        &self.attachments
    }

    pub fn bundle(&self) -> &Bundle {
        &self.bundle
    }

    /// Hex SHA-256 of the canonical bundle: the version hash.
    pub fn hash(&self) -> &str {
        &self.hash
    }

    pub fn parent(&self) -> Option<&str> {
        self.parent.as_deref()
    }

    /// The bundle as the JSON value the Auditor receives.
    pub fn to_value(&self) -> Value {
        self.bundle.to_value()
    }

    /// The frozen version as text, with its hash beside the bundle.
    pub fn to_json(&self) -> String {
        json!({
            "hash": self.hash,
            "parent": self.parent,
            "attachments": self.attachments,
            "bundle": self.bundle.to_value(),
        })
        .to_string()
    }

    /// Read a frozen version back. The bundle is hashed again; any difference from the stored hash
    /// is refused, whether the bundle or the hash was touched.
    pub fn from_json(text: &str) -> Result<Frozen, FreezeError> {
        let v: Value = serde_json::from_str(text).map_err(|_| FreezeError::Unreadable)?;
        let expected = v
            .get("hash")
            .and_then(Value::as_str)
            .ok_or(FreezeError::Unreadable)?
            .to_string();
        let parent = match v.get("parent") {
            Some(Value::String(p)) => Some(p.clone()),
            Some(Value::Null) | None => None,
            Some(_) => return Err(FreezeError::Unreadable),
        };
        let attachments: Attachments = match v.get("attachments") {
            Some(a) if !a.is_null() => {
                serde_json::from_value(a.clone()).map_err(|_| FreezeError::Unreadable)?
            }
            _ => return Err(AttachmentError::Missing.into()),
        };
        let bundle = Bundle::from_value(v.get("bundle").ok_or(FreezeError::Unreadable)?)?;
        let actual = bundle.hash()?;
        if actual != expected {
            return Err(FreezeError::HashMismatch { expected, actual });
        }
        attachments.check(&actual)?;
        Ok(Frozen {
            bundle,
            hash: actual,
            parent,
            attachments,
        })
    }
}

/// Every frozen version, found by hash.
#[derive(Debug, Default, Clone)]
pub struct VersionStore {
    versions: BTreeMap<String, Frozen>,
}

impl VersionStore {
    pub fn new() -> VersionStore {
        VersionStore::default()
    }

    /// Freeze a draft and keep it. The same content frozen twice gives the same hash and one entry.
    pub fn freeze(&mut self, draft: &Draft) -> Result<String, FreezeError> {
        let frozen = Frozen::freeze(draft)?;
        let hash = frozen.hash.clone();
        self.versions.entry(hash.clone()).or_insert(frozen);
        Ok(hash)
    }

    /// Keep a frozen version read back from text, after its hash was checked again.
    pub fn load(&mut self, text: &str) -> Result<String, FreezeError> {
        let frozen = Frozen::from_json(text)?;
        let hash = frozen.hash.clone();
        self.versions.entry(hash.clone()).or_insert(frozen);
        Ok(hash)
    }

    pub fn get(&self, hash: &str) -> Option<&Frozen> {
        self.versions.get(hash)
    }

    /// Hashes of every kept version, in order.
    pub fn hashes(&self) -> Vec<&str> {
        self.versions.keys().map(String::as_str).collect()
    }

    /// Changing a frozen version is never allowed. The edit is dropped and the owner is told to
    /// start a new draft.
    pub fn update(&mut self, hash: &str, _edited: Bundle) -> Result<(), FreezeError> {
        if self.versions.contains_key(hash) {
            Err(FreezeError::Frozen)
        } else {
            Err(FreezeError::Unknown)
        }
    }

    /// A new draft that starts as a copy of a frozen version and remembers it as its parent.
    pub fn new_draft(&self, hash: &str) -> Result<Draft, FreezeError> {
        let frozen = self.versions.get(hash).ok_or(FreezeError::Unknown)?;
        // The new draft starts without results: the old ones were about the old bundle.
        Ok(Draft {
            bundle: frozen.bundle.clone(),
            parent: Some(frozen.hash.clone()),
            attachments: None,
        })
    }
}
