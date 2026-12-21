# INC-1a build plan: waves, owners, and Wave 1 slices

Execution plan for the 73 tasks in [INC-1a-backlog.md](INC-1a-backlog.md) (`BP-11.1` to `BP-12.3`), grouped into dependency waves and assigned to Workers 1 to 5 so each wave is parallel-safe across crate modules.

- **UI framework (`D-07`):** Decided on 2026-12-21 (`KEP-19`, [ADR-0008](../../02-architecture/decisions/ADR-0008-screen-framework-tauri-web.md)): **Option B (Rust core + native web UI + Tauri 2; never a PWA)**. The 10 UI tasks below (marked `D-07` Option B) are unblocked on `D-07`. All 63 tasks for the Rust API, Builder, Auditor, Message Validator, ledger integration (`crates/reeve-receipts`), boarding-house pack, and mock connectors proceed in parallel.
- **Rust foundation:** `crates/reeve-receipts` already exists on `main`; new server and domain modules follow `ADR-0006` (`axum` API, shared Rust crates) and parity-test against the TypeScript reference.

## Summary by worker and wave

| Worker | Role focus | W1 | W2 | W3 | W4 | W5 | W6 | W7 | Total | `D-07` Option B UI |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Worker 1 | Security, verify (`VF`), passkey, ledger | 3 | 3 | 2 | 4 | 3 | 1 | 0 | **16** | 0 |
| Worker 2 | API requests, Builder gaps, codegen, repair | 4 | 2 | 2 | 2 | 2 | 2 | 0 | **14** | 0 |
| Worker 3 | Workflow triggers, predicates, compiler, runtime | 3 | 3 | 2 | 3 | 1 | 1 | 1 | **14** | 0 |
| Worker 4 | UX/DC screens and P2 decision handling | 1 | 1 | 1 | 3 | 3 | 0 | 5 | **14** | 10 |
| Worker 5 | Docs/copy, boarding-house data, mock connectors | 6 | 3 | 1 | 3 | 2 | 0 | 0 | **15** | 0 |
| **Total** | | **17** | **12** | **8** | **15** | **11** | **4** | **6** | **73** | **10** |

## Build waves dependency graph

```mermaid
flowchart LR
  subgraph W1["Wave 1: Foundations (17 tasks, no deps)"]
    W1_SEC["W1: T-VF-800, T-VF-802, T-VF-817"]
    W1_API["W2: T-AG-800, T-AG-803, T-AG-806, T-CT-800"]
    W1_WF["W3: T-WF-802, T-WF-803, T-WF-804"]
    W1_P2["W4: T-CT-801"]
    W1_MOCK["W5: T-CN-801, T-CN-803, T-DP-800, T-DP-801, T-WF-800, T-WF-806"]
  end

  subgraph W2["Wave 2: Core modules (12 tasks)"]
    W2_VF["W1: T-VF-811, T-VF-814, T-VF-816"]
    W2_BLD["W2: T-AG-804, T-AG-808"]
    W2_WF["W3: T-PL-800, T-WF-801, T-WF-805"]
    W2_PK["W5: T-AG-801, T-CN-800, T-CN-802"]
    W2_UI["W4: T-UX-800 (D-07 Option B)"]
  end

  subgraph W3["Wave 3: Orchestrators and compiler (8 tasks)"]
    W3_VF["W1: T-VF-803, T-VF-815"]
    W3_BLD["W2: T-AG-802, T-VF-801"]
    W3_CMP["W3: T-AG-807, T-CT-804"]
    W3_NOT["W5: T-DC-803"]
    W3_UI["W4: T-UX-801 (D-07 Option B)"]
  end

  subgraph W4["Wave 4: Audit prep, sim, passkey, validation gate (15 tasks)"]
    W4_AUD["W1: T-VF-804, T-VF-807, T-VF-808, T-CT-805"]
    W4_GL["W2: T-AG-805, T-VF-818"]
    W4_SIM["W3: T-WF-807, T-PL-802, T-VF-819"]
    W4_HLD["W4: T-DC-804, T-DC-805"]
    W4_DAT["W5: T-PL-801, T-VF-820, T-VF-810"]
    W4_UI["W4: T-DC-800 (D-07 Option B)"]
  end

  subgraph W5["Wave 5: Audit suite, bundle, retry, held inbox (11 tasks)"]
    W5_AUD["W1: T-VF-805, T-VF-806, T-VF-812"]
    W5_BND["W2: T-AG-809, T-AG-813"]
    W5_VER["W3: T-WF-808"]
    W5_INB["W4: T-CT-806"]
    W5_LES["W5: T-AG-812, T-AG-814"]
    W5_UI["W4: T-DC-801, T-CT-807 (D-07 Option B)"]
  end

  subgraph W6["Wave 6: Freeze, verdict, repair cap (4 tasks)"]
    W6_VER["W1: T-VF-809"]
    W6_REP["W2: T-AG-810, T-AG-811"]
    W6_FRZ["W3: T-WF-809"]
  end

  subgraph W7["Wave 7: Hash receipt check and approval UI (6 tasks)"]
    W7_CHK["W3: T-WF-810"]
    W7_UI["W4: T-CT-802, T-WF-811, T-VF-813, T-CT-803, T-DC-802 (D-07 Option B)"]
  end

  D07["D-07: Option B decided (KEP-19)"]

  W1_SEC --> W2_VF
  W1_API --> W2_BLD
  W1_API --> W2_WF
  W1_API --> W2_PK
  W1_API --> W2_UI
  W1_WF --> W2_BLD
  W1_WF --> W2_WF
  W1_P2 --> W2_WF
  W1_MOCK --> W2_WF
  W1_MOCK --> W2_PK

  W2_VF --> W3_VF
  W2_VF --> W3_CMP
  W2_WF --> W3_VF
  W2_WF --> W3_CMP
  W2_WF --> W3_UI
  W2_BLD --> W3_BLD
  W2_BLD --> W3_CMP
  W2_PK --> W3_CMP
  W1_SEC --> W3_BLD
  W1_SEC --> W3_NOT
  W1_MOCK --> W3_VF
  W1_MOCK --> W3_NOT

  W3_VF --> W4_AUD
  W3_VF --> W4_GL
  W3_VF --> W4_SIM
  W3_VF --> W4_DAT
  W3_BLD --> W4_GL
  W3_BLD --> W4_UI
  W3_BLD --> W4_DAT
  W3_CMP --> W4_AUD
  W3_CMP --> W4_SIM
  W3_CMP --> W4_HLD
  W3_CMP --> W4_DAT

  W4_AUD --> W5_AUD
  W4_GL --> W5_BND
  W4_GL --> W5_UI
  W4_SIM --> W5_VER
  W4_SIM --> W5_LES
  W4_SIM --> W5_UI
  W4_DAT --> W5_VER
  W4_DAT --> W5_LES
  W4_HLD --> W5_INB
  W3_NOT --> W5_INB
  W3_CMP --> W5_BND

  W5_AUD --> W6_VER
  W5_AUD --> W6_REP
  W5_BND --> W6_REP
  W5_BND --> W6_FRZ
  W5_VER --> W6_FRZ

  W6_FRZ --> W7_CHK
  W5_BND --> W7_CHK
  W6_VER --> W7_UI
  W4_AUD --> W7_UI
  W6_REP --> W7_UI

  D07 -.-> W2_UI
  D07 -.-> W3_UI
  D07 -.-> W4_UI
  D07 -.-> W5_UI
  D07 -.-> W7_UI
```

## Wave assignments and parallel module ownership

Every wave assigns disjoint Rust crate modules (`crate::module`) to active workers so parallel PRs do not edit the same files.

### Wave 1 (17 tasks, no dependencies)

| Worker | Crate module(s) | Tasks | `D-07` |
|---|---|---|---|
| Worker 1 | `reeve-verify::sanitize`, `reeve-verify::pseudonym` | `T-VF-800`, `T-VF-802`, `T-VF-817` | No |
| Worker 2 | `reeve-api::requests`, `reeve-builder::gaps`, `reeve-builder::codegen`, `reeve-control::limits` | `T-AG-800`, `T-AG-803`, `T-AG-806`, `T-CT-800` | No |
| Worker 3 | `reeve-workflow::triggers`, `reeve-workflow::predicates` | `T-WF-802`, `T-WF-803`, `T-WF-804` | No |
| Worker 4 | `reeve-control::p2_defs` | `T-CT-801` | No |
| Worker 5 | `reeve-connectors::mock_registry`, `reeve-connectors::pinning`, `reeve-packs::boarding_house`, `reeve-workflow::copy` | `T-CN-801`, `T-CN-803`, `T-DP-800`, `T-DP-801`, `T-WF-800`, `T-WF-806` | No |

### Wave 2 (12 tasks)

| Worker | Crate module(s) | Tasks | Depends on | `D-07` |
|---|---|---|---|---|
| Worker 1 | `reeve-verify::validator`, `reeve-verify::ledger_bridge` | `T-VF-816`, `T-VF-811`, `T-VF-814` | `T-VF-817`, `crates/reeve-receipts` | No |
| Worker 2 | `reeve-builder::gaps`, `reeve-builder::codegen` | `T-AG-804`, `T-AG-808` | `T-AG-803`, `T-AG-806`, `T-WF-803` | No |
| Worker 3 | `reeve-control::sandbox`, `reeve-workflow::recipe`, `reeve-workflow::steps` | `T-PL-800`, `T-WF-801`, `T-WF-805` | `T-CT-800`, `T-CT-801`, `T-WF-802`, `T-WF-803`, `T-WF-804`, `T-WF-806` | No |
| Worker 4 | `reeve-ui::intake` | `T-UX-800` | `T-AG-800`, `D-07` | **Option B (unblocked)** |
| Worker 5 | `reeve-packs::boarding_house`, `reeve-connectors::resolver`, `reeve-connectors::fallback` | `T-AG-801`, `T-CN-800`, `T-CN-802` | `T-AG-800`, `T-AG-806`, `T-CN-801`, `T-DP-800` | No |

### Wave 3 (8 tasks)

| Worker | Crate module(s) | Tasks | Depends on | `D-07` |
|---|---|---|---|---|
| Worker 1 | `reeve-verify::auditor`, `reeve-verify::validator` | `T-VF-803`, `T-VF-815` | `T-VF-802`, `T-PL-800`, `T-VF-816`, `T-VF-817`, `T-DP-801`, `T-VF-811` | No |
| Worker 2 | `reeve-builder::gaps`, `reeve-builder::tests_gen` | `T-AG-802`, `T-VF-801` | `T-AG-800`, `T-AG-803`, `T-AG-804`, `T-VF-800`, `T-AG-808` | No |
| Worker 3 | `reeve-builder::compiler`, `reeve-api::approval` | `T-AG-807`, `T-CT-804` | `T-WF-801`, `T-WF-805`, `T-AG-808`, `T-CN-800`, `T-VF-814`, `T-AG-800` | No |
| Worker 4 | `reeve-ui::recipe_view` | `T-UX-801` | `T-WF-801`, `T-WF-805`, `T-WF-806`, `D-07` | **Option B (unblocked)** |
| Worker 5 | `reeve-connectors::mock_notify` | `T-DC-803` | `T-CN-801`, `T-VF-817` | No |

### Wave 4 (15 tasks)

| Worker | Crate module(s) | Tasks | Depends on | `D-07` |
|---|---|---|---|---|
| Worker 1 | `reeve-verify::auditor`, `reeve-api::passkey` | `T-VF-804`, `T-VF-807`, `T-VF-808`, `T-CT-805` | `T-VF-803`, `T-DP-800`, `T-CN-803`, `T-VF-800`, `T-CT-804`, `T-VF-814` | No |
| Worker 2 | `reeve-api::goals`, `reeve-builder::validation_flow` | `T-AG-805`, `T-VF-818` | `T-AG-802`, `T-WF-800`, `T-CT-800`, `T-VF-815` | No |
| Worker 3 | `reeve-workflow::simulation`, `reeve-api::metrics`, `reeve-api::outbox_gate` | `T-WF-807`, `T-PL-802`, `T-VF-819` | `T-AG-807`, `T-WF-801`, `T-WF-805`, `T-WF-804`, `T-VF-815` | No |
| Worker 4 | `reeve-ui::decision_cards`, `reeve-control::approval_hold` | `T-DC-800` (`D-07` Option B), `T-DC-804`, `T-DC-805` | `T-AG-802`, `T-CT-801`, `T-CT-804`, `T-VF-814` | `T-DC-800` **Option B (unblocked)** |
| Worker 5 | `reeve-packs::synthetic_runner`, `reeve-verify::regressions`, `reeve-verify::verdict_copy` | `T-PL-801`, `T-VF-820`, `T-VF-810` | `T-AG-807`, `T-PL-800`, `T-DP-801`, `T-VF-815`, `T-VF-801`, `T-VF-803` | No |

### Wave 5 (11 tasks)

| Worker | Crate module(s) | Tasks | Depends on | `D-07` |
|---|---|---|---|---|
| Worker 1 | `reeve-verify::auditor` | `T-VF-805`, `T-VF-806`, `T-VF-812` | `T-VF-804`, `T-VF-807`, `T-VF-808`, `T-VF-803` | No |
| Worker 2 | `reeve-builder::bundle`, `reeve-builder::repair` | `T-AG-809`, `T-AG-813` | `T-AG-805`, `T-AG-807`, `T-CN-803`, `T-VF-818`, `T-VF-815` | No |
| Worker 3 | `reeve-workflow::versioning` | `T-WF-808` | `T-WF-807`, `T-PL-801`, `T-VF-801` | No |
| Worker 4 | `reeve-ui::decision_cards`, `reeve-ui::held_inbox`, `reeve-control::held_inbox` | `T-DC-801` (`D-07` Option B), `T-CT-807` (`D-07` Option B), `T-CT-806` | `T-AG-805`, `T-DC-800`, `T-VF-818`, `T-VF-819`, `T-DC-803`, `T-DC-804`, `T-DC-805` | `T-DC-801`, `T-CT-807` **Option B (unblocked)** |
| Worker 5 | `reeve-builder::lessons` | `T-AG-812`, `T-AG-814` | `T-CT-804`, `T-VF-814`, `T-VF-820`, `T-PL-802` | No |

### Wave 6 (4 tasks)

| Worker | Crate module(s) | Tasks | Depends on | `D-07` |
|---|---|---|---|---|
| Worker 1 | `reeve-verify::verdict` | `T-VF-809` | `T-VF-805`, `T-VF-806`, `T-VF-810`, `T-VF-811` | No |
| Worker 2 | `reeve-builder::repair` | `T-AG-810`, `T-AG-811` | `T-VF-805`, `T-VF-812`, `T-AG-809` | No |
| Worker 3 | `reeve-workflow::versioning` | `T-WF-809` | `T-WF-808`, `T-AG-809` | No |

### Wave 7 (6 tasks)

| Worker | Crate module(s) | Tasks | Depends on | `D-07` |
|---|---|---|---|---|
| Worker 3 | `reeve-workflow::versioning` | `T-WF-810` | `T-WF-809`, `T-AG-809` | No |
| Worker 4 | `reeve-ui::approval_card`, `reeve-ui::decision_cards` | `T-CT-802`, `T-WF-811`, `T-VF-813`, `T-CT-803`, `T-DC-802` | `T-VF-809`, `T-CT-805`, `T-WF-800`, `T-CN-800`, `T-AG-811`, `D-07` | **Option B (unblocked)** |

## UI tasks unblocked by `D-07` (Option B)

Hans decided `D-07` on 2026-12-21 (`KEP-19`, [ADR-0008](../../02-architecture/decisions/ADR-0008-screen-framework-tauri-web.md)): **Option B (Rust core + native web UI + Tauri 2; never a PWA)**. The 10 UI tasks below (whose Rust data/copy slices are already at `AUDIT`) are now unblocked for Option B screen wiring. All 63 backend, API, Builder, Auditor, Validator, ledger, pack, and mock-connector tasks remain independent.

- **Wave 2:** `T-UX-800` (intake UI)
- **Wave 3:** `T-UX-801` (draft recipe view)
- **Wave 4:** `T-DC-800` (P2 clarifying question UI)
- **Wave 5:** `T-DC-801` (P2 goal confirmation card), `T-CT-807` (held twice-failed draft card)
- **Wave 7:** `T-CT-802` (P2 approval card shell), `T-WF-811` (approval summary view), `T-VF-813` (Auditor proof badge), `T-CT-803` (monthly rupiah cost and cap), `T-DC-802` (P2 3-round fix-cap escalation card)

## Wave 1 PR slices

All 17 Wave 1 tasks split into 8 PR-sized slices, each kept under about 500 lines (implementation plus unit/Auditor checks) with disjoint module paths:

| Slice | Owner | Task IDs | Crate modules | Scope and line budget |
|---|---|---|---|---|
| `W1-S1` | Worker 1 | `T-VF-800`, `T-VF-802`, `T-VF-817` | `reeve-verify::sanitize`, `reeve-verify::pseudonym` | Untrusted input tagging, Builder note stripping, tenant pseudonymizer + egress canary (~350 lines) |
| `W1-S2` | Worker 2 | `T-AG-800`, `T-CT-800` | `reeve-api::requests`, `reeve-control::limits` | Owner request persistence with WIB timestamp + ask-first goal limit ceiling (`BR-001`) (~280 lines) |
| `W1-S3` | Worker 2 | `T-AG-803`, `T-AG-806` | `reeve-builder::gaps`, `reeve-builder::codegen` | Deterministic gap impact ranker + pure-Rust date math and unpaid filter (`Rp0` AI spend) (~320 lines) |
| `W1-S4` | Worker 3 | `T-WF-802`, `T-WF-803`, `T-WF-804` | `reeve-workflow::triggers`, `reeve-workflow::predicates` | Schedule-only gate, anti-loop/08:00 WIB bounds (`BR-005`), and 10 typed condition predicates (~380 lines) |
| `W1-S5` | Worker 4 | `T-CT-801` | `reeve-control::p2_defs` | Named P2 decision message schema bindings for ask-first recipe steps (~220 lines) |
| `W1-S6` | Worker 5 | `T-CN-801`, `T-CN-803` | `reeve-connectors::mock_registry`, `reeve-connectors::pinning` | Narrow mock connector trait bindings and schema-hash pinning (`BR-028`) (~300 lines) |
| `W1-S7` | Worker 5 | `T-DP-800`, `T-DP-801` | `reeve-packs::boarding_house` | Boarding-house rent audit check selector and deterministic amount/room/due-date fixture verifier (~320 lines) |
| `W1-S8` | Worker 5 | `T-WF-800`, `T-WF-806` | `reeve-workflow::copy` | Plain-word goal sentence formatter and EN/ID step labels with banned-jargon lint (~250 lines) |
