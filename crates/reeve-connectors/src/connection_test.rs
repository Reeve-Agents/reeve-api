//! Test a mock connection (T-CN-922, BP-14.2.3, F-CN-02).
//!
//! Plain code only: no network, no model call, no clock (the date comes from the caller). After an
//! app is connected, Reeve reads one harmless fake item through one approved read-only action and
//! records only the result: never the item itself. Nothing is sent and no account is touched.
//!
//! The test fails closed. A connection counts as ready only when the test read worked; a failed read,
//! an app that cannot be reached, an action that is not read only, an action nobody approved or an
//! item that looks like a secret all leave the connection on hold, with one plain sentence for the
//! owner in English and Indonesian.

use crate::mock_build::looks_secret;
use crate::mock_registry::Mode;
use crate::open_standard::Pinned;
use reeve_receipts::body::{Body, OperationBody, OperationEvent};
use reeve_receipts::sha256_hex;
use reeve_receipts::short_id;
use reeve_workflow::copy::Locale;

/// Longest test item Reeve accepts, in characters.
pub const MAX_ITEM_CHARS: usize = 500;
/// The rail name written on the receipt.
pub const RAIL: &str = "mock_connector";

/// One harmless fake item, as a mock app returns it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub text: String,
}

/// Why a test read did not work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeError {
    /// The app answered with an error or refused the read.
    Failed,
    /// The app could not be reached at all.
    Unavailable,
}

/// The one thing a test may do: read through a named action. There is no way to write.
pub trait Probe {
    fn read(&self, tool_id: &str) -> Result<Item, ProbeError>;
}

/// A mock app for tests. It counts calls, so a test can prove nothing else was touched.
#[derive(Debug)]
pub struct MockApp {
    answer: Result<Item, ProbeError>,
    calls: std::cell::RefCell<Vec<String>>,
}

impl MockApp {
    pub fn works(item: Item) -> Self {
        Self {
            answer: Ok(item),
            calls: Default::default(),
        }
    }
    pub fn failing() -> Self {
        Self {
            answer: Err(ProbeError::Failed),
            calls: Default::default(),
        }
    }
    pub fn unavailable() -> Self {
        Self {
            answer: Err(ProbeError::Unavailable),
            calls: Default::default(),
        }
    }
    /// Every action this mock app was asked to run, in order.
    pub fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }
}

impl Probe for MockApp {
    fn read(&self, tool_id: &str) -> Result<Item, ProbeError> {
        self.calls.borrow_mut().push(tool_id.to_string());
        self.answer.clone()
    }
}

/// Why a connection is on hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    /// The test read was refused or returned something Reeve will not record.
    Failed,
    /// The app could not be reached.
    Unavailable,
    /// The chosen action cannot be used for a test: not approved, not read only, or no valid date.
    NotTestable,
}

impl Held {
    pub fn code(self) -> &'static str {
        match self {
            Held::Failed => "failed",
            Held::Unavailable => "unavailable",
            Held::NotTestable => "not_testable",
        }
    }
}

/// What the owner may let the app do, as counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MayDo {
    pub looks: usize,
    pub changes: usize,
}

/// The result of one connection test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Connection {
    /// The test read worked. `digest` is a hash of the item, never the item.
    Connected {
        app: String,
        date: String,
        may_do: MayDo,
        digest: String,
    },
    Held {
        app: String,
        why: Held,
    },
}

fn plain_date(d: &str) -> bool {
    let b = d.as_bytes();
    b.len() == 10
        && b.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
}

/// Read one harmless item through `tool_id` and record the result. `date` is `YYYY-MM-DD`.
pub fn test_connection(
    pinned: &Pinned,
    probe: &dyn Probe,
    tool_id: &str,
    date: &str,
) -> Connection {
    let held = |why| Connection::Held {
        app: pinned.server.clone(),
        why,
    };
    let scope = format!("{}:read", pinned.server);
    // Only an approved action that only looks may be used. A write action is never called.
    if !plain_date(date) || pinned.bind(Mode::Read, &[tool_id], &[&scope]).is_err() {
        return held(Held::NotTestable);
    }
    let item = match probe.read(tool_id) {
        Ok(item) => item,
        Err(ProbeError::Unavailable) => return held(Held::Unavailable),
        Err(ProbeError::Failed) => return held(Held::Failed),
    };
    // An empty, huge or secret-looking item is not recorded: fail closed.
    if item.text.trim().is_empty()
        || item.text.chars().count() > MAX_ITEM_CHARS
        || looks_secret(&item.text)
    {
        return held(Held::Failed);
    }
    let looks = pinned
        .tool_ids()
        .iter()
        .filter(|id| pinned.bind(Mode::Read, &[**id], &[&scope]).is_ok())
        .count();
    Connection::Connected {
        app: pinned.server.clone(),
        date: date.to_string(),
        may_do: MayDo {
            looks,
            changes: pinned.tool_ids().len() - looks,
        },
        digest: sha256_hex(item.text.as_bytes()),
    }
}

impl Connection {
    /// True only when the test read worked. Everything else is not ready (fail closed).
    pub fn is_ready(&self) -> bool {
        matches!(self, Connection::Connected { .. })
    }

    /// One plain sentence for the owner. No technical words.
    pub fn owner_message(&self, locale: Locale) -> String {
        match (self, locale) {
            (Connection::Connected { app, date, may_do, .. }, Locale::En) => format!(
                "Connected to {app} on {date}. It may look at information in {} way(s) and change things in {} way(s). Every use still asks you first.",
                may_do.looks, may_do.changes
            ),
            (Connection::Connected { app, date, may_do, .. }, Locale::Id) => format!(
                "Terhubung ke {app} pada {date}. Boleh melihat informasi dengan {} cara dan mengubah sesuatu dengan {} cara. Setiap pemakaian tetap bertanya dulu kepada Anda.",
                may_do.looks, may_do.changes
            ),
            (Connection::Held { app, why: Held::Unavailable }, Locale::En) => format!(
                "{app} could not be reached. Nothing was read or sent. The connection stays on hold until a test works."
            ),
            (Connection::Held { app, why: Held::Unavailable }, Locale::Id) => format!(
                "{app} tidak bisa dihubungi. Tidak ada yang dibaca atau dikirim. Sambungan ditahan sampai tes berhasil."
            ),
            (Connection::Held { app, why: Held::Failed }, Locale::En) => format!(
                "The test with {app} did not work. Nothing was sent. The connection stays on hold until a test works."
            ),
            (Connection::Held { app, why: Held::Failed }, Locale::Id) => format!(
                "Tes dengan {app} tidak berhasil. Tidak ada yang dikirim. Sambungan ditahan sampai tes berhasil."
            ),
            (Connection::Held { app, why: Held::NotTestable }, Locale::En) => format!(
                "{app} could not be tested safely, so it stays on hold. Nothing was read or sent."
            ),
            (Connection::Held { app, why: Held::NotTestable }, Locale::Id) => format!(
                "{app} tidak bisa diuji dengan aman, jadi ditahan. Tidak ada yang dibaca atau dikirim."
            ),
        }
    }

    /// The receipt body that records the result. It holds the digest, never the item.
    /// `at`, `operation_id` and `receipt_hash` come from the caller.
    pub fn receipt(&self, tool_id: &str, at: &str, operation_id: &str, receipt_hash: &str) -> Body {
        let (event, r#ref) = match self {
            Connection::Connected { digest, .. } => (
                OperationEvent::MessageLogged,
                format!("connection_ok:{tool_id}:{}", short_id(digest, 16)),
            ),
            Connection::Held { why, .. } => (
                OperationEvent::ExceptionRaised,
                format!("connection_held:{}:{tool_id}", why.code()),
            ),
        };
        Body::Operation(OperationBody {
            at: at.to_string(),
            operation_id: operation_id.to_string(),
            rail: RAIL.to_string(),
            event,
            tenant: None,
            amount: None,
            r#ref: Some(r#ref),
            channel: None,
            receipt_hash: receipt_hash.to_string(),
            recipe_version_hash: None,
        })
    }
}
