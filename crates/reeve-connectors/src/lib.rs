//! Mock connectors for INC-1a (W1-S6: T-CN-801, T-CN-803).
//!
//! Plain code only: no network, no model call, no clock. A connector tool is an action an automation
//! may call on an app. In INC-1a every app is a mock, so nothing real can be read or sent.
//!
//! - [`mock_registry`]: the approved mock tools and the rule that each step binds exactly one narrow
//!   action, never a wildcard (T-CN-801).
//! - [`pinning`]: the tool list is pinned in the version manifest by description, input schema, mode
//!   and scope. Any change is refused with a `refused_tool_drift` receipt (T-CN-803, BR-028).

pub mod mock_registry;
pub mod pinning;

pub use mock_registry::{
    approved_tools, bind_step, tool, BindError, Binding, Mode, ToolSpec, READ_TOOL, WRITE_TOOL,
};
pub use pinning::{
    check_tools, pin_tools, refusal_body, Drift, Manifest, Pin, PinError, REFUSED_TOOL_DRIFT,
};
