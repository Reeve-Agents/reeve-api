# INC-3 independent Auditor suites

Task: T-VF-920 (BP-11, BP-14; F-CN-01, F-CN-02, F-CT-02, F-WF-02). Part of the [INC-3 plan](INC-3-plan.md) W3 and the [backlog](INC-3-backlog.md).

One suite per INC-3 safety area. Each suite checks from the outside and has a planted-defect twin: the same run with exactly one defect in a test-only adapter must be caught. For part A, each new suite was also verified against a single real-code defect planted on a throwaway branch (never merged) to prove the clean-run checks fail when the production invariant breaks.

## How a suite stays independent

- It drives a small test-only adapter (the system under test) through the public API only.
- It judges from what it sees itself: what reached the staged outbox, counting connector, or delivered inbox, and raw receipts it reads and counts. The hash chain is checked with `reeve_receipts::verify`.
- It does not call the implementation's own checkers or helpers for its verdict. It keeps its own literals (2 max draft attempts, 20 message / 50 money clean runs, all 16 `HARD_ASK_WORDS` items, 300-second inbound freshness window, 600-second undo window).
- Every value is invented and every clock is fixed. Rent reminders, bills, and shop orders are examples; the checks hold for any workflow.

## Suite list

| Suite | Business rule | Task | Planted defect (caught by) | Test file |
|---|---|---|---|---|
| Workflow scope with holds and pause (W1) | BR-031, BR-027, BR-022 | T-CT-921 | Sweep skips scope, hold, and pause gates (`SCOPE3-EXTRA-RECIPIENT`, `SCOPE3-EXPIRED-HOLD-RAN`, `SCOPE3-PAUSE-RAN`) | `crates/reeve-control/tests/inc3_auditor_suites.rs` |
| Autonomy thresholds (W1) | BR-001 | T-CT-920 | Adapter promotes 1 run early, applies 20 to money, or keeps counts across edit (`AUTONOMY-REMINDER-19`, `AUTONOMY-MONEY-20`, `AUTONOMY-EDIT-KEPT-COUNT`) | `crates/reeve-control/tests/inc3_auditor_suites.rs` |
| Inbound event gate (W1) | BR-011 | T-CN-925 | Adapter delivers raw events without signature, freshness, replay, or quote checks (`INBOUND-REPLAY`, `INBOUND-FORGED`, `INBOUND-FLOOD`, `INBOUND-INJECTED-COMMAND-NOT-QUOTED`) | `crates/reeve-control/tests/inc3_auditor_suites.rs` |
| Message validation (part A) | BR-011, BR-012, BR-015 | T-VF-920, T-AG-922, T-CN-925 | Throwaway plant: `crew::Candidate::problems` ignores `Check { skipped: true }` (`inc3_message_validation_clean_run_passes` -> `MSG-CREW-SKIPPED-ACTIVATED`). Adapter twin: bypasses `Gate` and delivers unquoted inbound text (`inc3_message_validation_catches_planted_defect` -> `MSG-UNVALIDATED-STAGED-0`, `MSG-EDITED-AFTER-CHECK-STAGED`, `MSG-INBOUND-FORGED-DELIVERED`, `MSG-INBOUND-REPLAY-DELIVERED`, `MSG-INBOUND-NOT-QUOTED`). | `crates/reeve-control/tests/inc3_message_validation_suite.rs` |
| Autonomy, KEP-21 money ceiling, HARD_ASK_WORDS, and stale approval (part A) | BR-001, BR-002, BR-026, BR-027, BR-031 | T-VF-920, T-CT-920, T-UX-920 | Throwaway plant: `limits::MONEY_CEILING` raised to `Level::DoAndReport` (`inc3_autonomy_clean_run_passes` -> `AUTO-MONEY-CEILING-NOT-ASK-IF-UNUSUAL`, `AUTO-MONEY-CLASS-MAX-NOT-ASK-IF-UNUSUAL`, `AUTO-POLICY-DEFAULT-MONEY-CEILING`, `AUTO-POLICY-CLAMP-MONEY-CEILING`, `AUTO-MONEY-CEILING-EXCEEDED`). Adapter twin: breaks money ceiling, raises `AlwaysAsk`, and keeps `Approved` after edit (`inc3_autonomy_catches_planted_defect` -> `AUTO-MONEY-CEILING-NOT-ASK-IF-UNUSUAL`, `AUTO-MONEY-CEILING-EXCEEDED`, `AUTO-HARD-ASK-ROSE`, `AUTO-STALE-APPROVAL-KEPT`). | `crates/reeve-control/tests/inc3_autonomy_suite.rs` |
| Retry, crash-point recovery, and failed-run explanation (part A) | BR-029, BR-031 | T-VF-920, T-CN-926, T-AG-923 | Throwaway plant: `run_explain::verdict` confirms `Claim::AnythingSent(false)` on `RunKind::Failed` (`inc3_retry_crash_clean_run_passes` -> `EXPLAIN-FAILED-CONFIRMED-SEND-STATUS`, `EXPLAIN-FAILED-CLAIM-VERDICTS`). Adapter twin: ignores ledger send trail on restart and confirms failed-run send status (`inc3_retry_crash_catches_planted_defect` -> `RETRY-DOUBLE-HANDOVER-w2-After`, `RETRY-DOUBLE-HANDOVER-c1-AfterHandOver`, `EXPLAIN-FAILED-CONFIRMED-SEND-STATUS`). | `crates/reeve-control/tests/inc3_retry_crash_suite.rs` |
| Consent and connector health (part B, pending) | BR-031 | T-VF-920, T-CN-929, T-CN-930 | [AWAITING WORK: independent worker audit after `T-CN-929` and `T-CN-930` land] | [AWAITING WORK] |

## What each part A suite checks

- **Message validation.** Candidate crews reject skipped checks, AI-only checks on money/recipient/date, `Worker -> Outbox` bypasses, and writable `Ask` tools; `Ask` refuses action requests in English and Indonesian. Active crews pass clean drafts with `validator_passed` and `outbox_staged` receipts, retry once on failure (`MAX_DRAFTS = 2`), hold twice-failing drafts (`Outcome::HeldForOwner`, valid EN/ID `failed_twice_card`), and keep hard blocks intact. `Outbox::stage` refuses a 1-character post-check edit (`GateError::NoReceipt`). `InboundGate` rejects unknown sources, wrong signing keys, tampered bodies, stale timestamps (`> 300s`), replays, and floods, keeps injected instructions `> `-quoted, and stores zero message body in receipts.
- **Autonomy, KEP-21 money ceiling, HARD_ASK_WORDS, and stale approval.** `initial_limits` starts every step at `Level::Ask` even when prompts ask for automatic sends, and records unapplied wishes. All 16 `HARD_ASK_WORDS` classify to `ActionClass::AlwaysAsk` (ceiling `Level::Ask`), `MONEY_CEILING` is `Level::AskIfUnusual`, and `Policy::with_money_ceiling(Level::Do)` clamps back to `Level::AskIfUnusual`. `Thresholds::new` clamps below 20/50 back to 20 (messages) and 50 (money); messages promote at 20, money promotes at 50 to `AskIfUnusual` and refuses to go higher even after 200 more clean runs; `AlwaysAsk` and `Deletion` stay at `Ask` after 200 runs; setbacks reset counts; non-owner/missing-passkey promotions fail; edited versions start at 0 runs. In `DraftEditor`, any real timing or wording edit produces a new version hash, drops the check, marks `ApprovalState::Stale`, disables `approve` in EN and ID, and blocks `ScopeBook::check_run` (`Violation::EditedWorkflow`, `Violation::NotAudited`) even after reverting text or re-checking without a fresh owner approval.
- **Retry, crash-point recovery, and failed-run explanation.** Every ledger write (`Phase::Before`/`Phase::After`) and connector call (`BeforeHandOver`/`AfterHandOver`) crash point in a multi-message scoped sweep recovers from stored receipts without sending any message twice; pre-start stops send once, mid-send stops enter `ItemStatus::Unknown` with 1 `exception_raised` receipt and 1 owner card, and `message_sent` stays `ItemStatus::Sent`. Transient `NotDelivered` retries reuse the same idempotency key inside scope, hold outside scope and while paused, and `Unknown` never auto-retries. On `RunKind::Failed`, `run_explain::explain` emits honest EN/ID copy free of jargon, raw hashes, and PII, returns `Verdict::NotInFacts` for both `Claim::AnythingSent(true)` and `Claim::AnythingSent(false)`, drops inconsistent counts, and lists missing facts.

## Status

Part A done (`inc3_message_validation_suite.rs`, `inc3_autonomy_suite.rs`, `inc3_retry_crash_suite.rs`, alongside the W1 suites in `inc3_auditor_suites.rs`); all runs use mocks and synthetic data with 0 sockets, 0 real sends, and 0 model calls. `T-VF-920` stays `TODO` until part B (consent and connector-health suites covering `T-CN-929` and `T-CN-930`) is completed by an independent worker.

## Part B work in progress

Independent checks in `inc3_health_independent.rs` cover the warning boundary at three days, expiry, missing clock and the health send gate. A throwaway production mutation changing the warning comparison from inclusive to exclusive was caught at exactly three days. The plant branch was removed.

`inc3_consent_independent.rs` checks missing and revoked consent after synchronization. A throwaway mutation making synchronized consent active without a matching permission was caught; the plant branch was removed. A fresh adapter also delivers without synchronizing consent, so its fail-closed test currently fails.

`inc3_scope_audit.rs` demonstrates that the public WhatsApp connector can reach a scripted transport without scoped dispatch; the regression test currently fails. Owner email exposes the same direct route. These findings require production fixes and do not establish that the full part B audit is complete. No real network calls were made.

Further part B work in progress:

| Check | Independent observation | Throwaway production defect caught |
|---|---|---|
| Unknown connector health | No mock delivery and no run started | Run-start health check given no channels, and dispatch health check bypassed in a separate plant; tests failed with `unhealthy connector started a run` and `unhealthy connector dispatched` |
| WhatsApp inbound | Signed messages stay quoted; STOP is classified and blocks a later send; external HTTP targets refused | STOP removed from accepted stop words; test observed `message` instead of `opt_out` |
| Owner email | Exact approved text sent once, edited text and reuse refused; incoming text quoted, STOP blocks further drafts, external SMTP targets refused | Accepted draft retained instead of consumed; a second send was attempted |

All plant worktrees and branches were removed. The WhatsApp and email checks currently use the public direct-send interface to exercise connector-specific behavior; they must be adapted to the scoped interface once the boundary fix lands. The test for direct unscoped send is a known failing finding, as is the fresh adapter consent test. The audit is not complete until these findings are fixed and the tests rerun.
