# Web view integration contract (INC-2)

Status: proposed (`T-UX-902`, `F-UX-06`, `SEQ-UX-06`). Framework decided on 2026-12-21 (KEP-19, `D-07` Option B: Rust core + native web UI + Tauri 2; [ADR-0008](../../02-architecture/decisions/ADR-0008-screen-framework-tauri-web.md)); screen rendering is unblocked. Reeve is an ordinary web application and never a PWA (`KEP-12`, `installable_pwa: false`).

Source module: [`crates/reeve-control/src/web_contract.rs`](../../../crates/reeve-control/src/web_contract.rs).

## Envelope (`WebView<T>`)

Every INC-2 web view serialises with `serde` using `snake_case` field names and `"state"` as the variant tag (`contract_version: "inc2.v1"`).

| `state` | Required fields | `can_approve` | Purpose |
|---|---|---|---|
| `loading` | `contract_version`, `installable_pwa`, `screen`, `lang`, `message`, `cancel_label`, `can_approve` | Always `false` | Shown while workspace data is fetched; includes a plain cancel label |
| `offline` | `contract_version`, `installable_pwa`, `screen`, `lang`, `message`, `next_step`, `retry_label`, `can_approve`, `stale_note`, `cached` | Always `false` | Blocks approval and sending; optional `cached` payload has approve actions stripped and carries `stale_note` |
| `error` | `contract_version`, `installable_pwa`, `screen`, `lang`, `kind`, `message`, `next_step`, `retry_label`, `can_approve`, `prompt` | Always `false` | Shows business impact and next step without raw codes; `session_expired` carries the F-UX-06 `"Sign in again?"` P2 prompt |
| `ready` | `contract_version`, `installable_pwa`, `screen`, `lang`, `can_approve`, `data` | Matches `data` | Renders the underlying INC-2 view model directly |

## Reused INC-2 view payloads

The contract wraps existing Rust view types without duplicating their structs:

| `screen` value | Reused type | Source module |
|---|---|---|
| `decision_inbox` | `DecisionInboxView` | [`decision_inbox.rs`](../../../crates/reeve-control/src/decision_inbox.rs) |
| `deadline` | `DeadlineContractView` (`DeadlineView`) | [`decision_deadline.rs`](../../../crates/reeve-control/src/decision_deadline.rs) |
| `spend_limit` | `SpendLimitView` (`HoldCard`) | [`spend_limit.rs`](../../../crates/reeve-control/src/spend_limit.rs) |
| `workflow_scope` | `WorkflowScopeView` (`ScopeCard`) | [`workflow_scope.rs`](../../../crates/reeve-control/src/workflow_scope.rs) |
| `daily_view` | `DailyView` | [`daily_view.rs`](../../../crates/reeve-control/src/daily_view.rs) |
| `health_status` | `HealthStatusView` (`Status`) | [`status_view.rs`](../../../crates/reeve-control/src/status_view.rs) |
| `explain_first` | `ExplainFirstView` | [`explain_first.rs`](../../../crates/reeve-control/src/explain_first.rs) |

## Error kinds (`WebErrorKind`)

| `kind` | Business meaning |
|---|---|
| `session_expired` | Session ended; includes F-UX-06 `"Sign in again?"` P2 prompt (`Sign in` recommended, `Not now`, `Explain first`) |
| `unauthorized` | Role cannot approve on this screen |
| `other_owner` | Input mixed another owner; refuses the whole view without naming the other owner |
| `version_changed` | Underlying action changed after hold; old approval is void |
| `clock_unavailable` | Current time unavailable; approvals paused safely |
| `wrong_language` | Mixed language in view input; view held safely |
| `unavailable` | Workspace or explanation data could not be loaded |
