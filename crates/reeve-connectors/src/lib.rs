//! Mock connectors for INC-1a (W1-S6: T-CN-801, T-CN-803, T-CN-800, T-CN-802).
//!
//! Plain code only: no network, no model call, no clock. A connector tool is an action an automation
//! may call on an app. In INC-1a every app is a mock, so nothing real can be read or sent.
//!
//! - [`mock_registry`]: the approved mock tools and the rule that each step binds exactly one narrow
//!   action, never a wildcard (T-CN-801).
//! - [`pinning`]: the tool list is pinned in the version manifest by description, input schema, mode
//!   and scope. Any change is refused with a `refused_tool_drift` receipt (T-CN-803, BR-028).
//! - [`resolver`]: each step of a recipe resolves to one narrow action and a code-first rupiah
//!   estimate before the build starts (T-CN-800).
//! - [`mock_notify`]: a minimal approval notice for the mock chat, a secure expiring link and
//!   nothing private (T-DC-803).
//! - [`fallback`]: an unlinked app raises a decision card, default pause, never a silent fallback
//!   to the mock chat (T-CN-802).

pub mod fallback;
pub mod mock_notify;
pub mod mock_registry;
pub mod pinning;
pub mod resolver;

pub use fallback::{check_linked, decide, Availability, Card, Choice, Outcome};
pub use mock_notify::{
    notice, Issued, LinkBook, LinkError, Notice, LINK_BASE, LINK_TTL_SECS, MIN_SEED_LEN,
};
pub use mock_registry::{
    app, approved_tools, apps, bind_step, tool, AppSpec, BindError, Binding, Mode, ToolSpec,
    READ_TOOL, WRITE_TOOL,
};
pub use pinning::{
    check_tools, pin_tools, refusal_body, Drift, Manifest, Pin, PinError, REFUSED_TOOL_DRIFT,
};
pub use resolver::{
    cost_line, resolve_recipe, ActionWish, RecipeManifest, ResolveError, StepWish, Work,
};
