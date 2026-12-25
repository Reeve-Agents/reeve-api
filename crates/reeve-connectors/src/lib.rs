//! Mock connectors for INC-1a (W1-S6: T-CN-801, T-CN-803, T-CN-800, T-CN-802).
//!
//! Plain code only: no network, no model call, no clock. A connector tool is an action an automation
//! may call on an app. In INC-1a every app is a mock, so nothing real can be read or sent.
//!
//! - [`mock_registry`]: the approved mock tools and the rule that each step binds exactly one narrow
//!   action, never a wildcard (T-CN-801).
//! - [`pinning`]: the tool list is pinned in the version manifest by description, input schema, mode
//!   and scope. Any change is refused with a `refused_tool_drift` receipt (T-CN-803, BR-028).
//! - [`open_standard`]: a synthetic open-standard connector. Its tool list is discovered, shown in
//!   plain words, and only the tools the owner approves are pinned. A changed or unapproved tool is
//!   refused (T-CN-927, BP-14.4.1).
//! - [`mock_build`]: the Builder writes a narrow connector from fixture documentation, an Auditor
//!   suite plants defects, and the owner approves one exact version that is then pinned
//!   (T-CN-928, BP-14.4.2, BP-14.4.3).
//! - [`connection_test`]: after connecting, read one harmless fake item through an approved read
//!   action and record the result. A failed or unreachable app stays on hold (T-CN-922, BP-14.2.3).
//! - [`resolver`]: each step of a recipe resolves to one narrow action and a code-first rupiah
//!   estimate before the build starts (T-CN-800).
//! - [`mock_notify`]: a minimal approval notice for the mock chat, a secure expiring link and
//!   nothing private (T-DC-803).
//! - [`fallback`]: an unlinked app raises a decision card, default pause, never a silent fallback
//!   to the mock chat (T-CN-802).
//! - [`consent`]: narrow consent description in English and Indonesian, rejecting broader or
//!   missing permissions (T-CN-920, BP-14.2.1).
//! - [`consent_store`]: fake persistent permission storage with opaque credential references,
//!   revocation deletion, and suspect-connector blocking (T-CN-921, BP-14.2.2, BP-14.5).
//! - [`cards`]: the card of a place, one file for each, read by one engine (T-CN-755, BP-16.6).
//! - [`forms`]: opening a file of the owner safely: shapes, limits and the sentences of every
//!   refusal (T-CN-756, BP-14.9.1).
//! - [`vault`]: local-first OS keychain vault adapter (`keyring`) storing connector secrets behind
//!   opaque [`SecretRef`] handles and failing closed when locked or unreachable (T-PL-921, KEP-20).

pub mod cards;
pub mod connection_test;
pub mod consent;
pub mod consent_store;
pub mod credential_boundary;
pub mod fake_server;
pub mod fake_smtp;
pub mod fallback;
pub mod forms;
pub mod http_wire;
pub mod mail_out;
pub mod mock_build;
pub mod mock_notify;
pub mod mock_registry;
pub mod open_standard;
pub mod pinning;
pub mod resolver;
pub mod smtp_wire;
pub mod vault;
pub mod whatsapp_wire;

pub use connection_test::{
    test_connection, Connection, Held, Item, MayDo, MockApp, Probe, ProbeError,
};
pub use consent::{
    consent_hash, describe_narrow_consent, narrow_request_from_tools, validate_action,
    validate_request, ActionKind, ConsentAction, ConsentChoice, ConsentDescription, ConsentError,
    ConsentRequest, DescribedAction, LocalizedConsent,
};
pub use consent_store::{
    ActionOutcome, ActionRecord, CredentialError, CredentialRef, FakePermissionStore, StoreOpError,
    StoreRestoreError, StoredPermission,
};
pub use credential_boundary::{scrub_secret, secret_ref_for, ConnectorCredentials, REDACTED};
pub use fallback::{check_linked, decide, Availability, Card, Choice, Outcome};
pub use mock_build::{
    approve_version, audit, build, request_approval, run_suite, ApprovalError, ApprovalRequest,
    BuildError, Connector, Defect, SuiteReport, START_AUTONOMY,
};
pub use mock_notify::{
    notice, Issued, LinkBook, LinkError, Notice, LINK_BASE, LINK_TTL_SECS, MIN_SEED_LEN,
};
pub use mock_registry::{
    app, approved_tools, apps, bind_step, bind_step_in, tool, AppSpec, BindError, Binding, Mode,
    ToolSpec, READ_TOOL, WRITE_TOOL,
};
pub use open_standard::{
    approve, discover, ApproveError, DiscoverError, Discovered, Discovery, Pinned, Refusal,
    ReviewLine,
};
pub use pinning::{
    check_tools, pin_tools, refusal_body, Drift, Manifest, Pin, PinError, REFUSED_TOOL_DRIFT,
};
pub use resolver::{
    cost_line, resolve_recipe, ActionWish, RecipeManifest, ResolveError, StepWish, Work,
};
pub use vault::{
    map_keyring_error, vault_receipt, ConnectorSecretBoundary, InMemoryVault, KeyringVault,
    SecretRef, SecretValue, SecretVault, VaultError, VaultEvent, VaultHold, VaultHoldReason,
    DEFAULT_VAULT_SERVICE, MAX_SECRET_BYTES, MAX_SEGMENT_LEN, VAULT_RAIL,
};
