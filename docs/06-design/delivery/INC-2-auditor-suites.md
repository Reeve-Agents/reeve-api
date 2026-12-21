# INC-2 independent Auditor suites

Task: T-VF-902 (BP-8.3; F-VF-06, F-CT-04, F-CT-05, F-PL-08). Part of the [INC-2 plan](INC-2-plan.md) W3 and the [backlog](INC-2-backlog.md).

One suite per INC-2 safety area. Each suite checks from the outside and has a planted-defect twin: the same run with exactly one defect in a test-only adapter must be caught.

## How a suite stays independent

- It drives a small test-only adapter (the system under test) through the public API only.
- It judges from what it sees itself: calls that reached a counting connector or counter, and raw receipts it reads and counts. The hash chain is checked with `reeve_receipts::verify`.
- It does not call the implementation's own checkers or helpers for its verdict. It keeps its own literals (24 hours as 86,400 seconds, the Rp100,000 cap, receipt field names).
- The defect is a fake or a flag in test code. No production path has a defect switch.
- Every value is invented and every clock is fixed. Rent reminders are one example; the checks hold for any outbound action.

## Suite list

| Suite | Business rule | Task | Planted defect (caught by) | Test file |
|---|---|---|---|---|
| Global pause | BR-022 | T-CT-900 | Sweep sends straight to the connector, skipping the pause gate (`PAUSE-CALL-WHILE-PAUSED`) | `crates/reeve-control/tests/inc2_auditor_suites.rs` |
| 24-hour expiry | BR-027, BR-026 | T-CT-902 | Expiry sweep reads the clock one hour behind (`EXPIRY-MISSED-AT-24H`) | `crates/reeve-control/tests/inc2_auditor_suites.rs` |
| Spend cap | BR-023 | T-CT-901 | A paid call runs after the budget said hold (`SPEND-CALL-OVER-CAP`) | `crates/reeve-control/tests/inc2_auditor_suites.rs` |
| Crash recovery | BR-026, BR-027, BR-029 | T-CT-804, T-CT-902 | Restart forgets the saved approvals (`RECOVERY-APPROVAL-LOST`) | `crates/reeve-control/tests/inc2_auditor_suites.rs` |
| Workflow scope | BR-031 | T-CT-014 | Sweep leaves out the scope gate (`SCOPE-EXTRA-RECIPIENT`) | `crates/reeve-control/tests/inc2_auditor_suites.rs` |
| External text privacy | BR-014 | T-VF-901 | The raw request goes on the wire, no pseudonymising (`PRIVACY-PLANTED-VALUE-ON-WIRE`) | `crates/reeve-verify/tests/inc2_privacy_suite.rs` |
| Candidate isolation | none (F-PL-03, SEQ-PL-03) | T-PL-901 | The capability list is built from what the candidate asks for, not from the declared list (`ISOLATION-UNDECLARED-REACHED-ENFORCER`) | `crates/reeve-verify/tests/inc2_isolation_suite.rs` |

## What each suite checks

- **Global pause.** Staff and viewers cannot pause or restart (no receipt written). While paused, 0 messages reach the connector and items stay staged, also after a restart from the stored receipts. A restart without a passkey record changes nothing. After an owner restart each message goes out exactly once. One pause receipt, one restart receipt with a credential, chain intact.
- **24-hour expiry.** One second before 24 hours nothing expires and an answer still works. At exactly 24 hours only the unanswered approval expires, with one declined receipt by the deadline. A late yes is refused and the version never runs. The answered one stays runnable. A second sweep writes nothing.
- **Spend cap.** Exact-fit calls pass, one rupiah more is held and no call is made. An unknown price is held. Reserved rupiah in the month equals the cap and never exceeds it. Calls made equal reserve receipts. A new month starts a new budget. A paused system makes no paid call.
- **Crash recovery.** A save failure after the receipt was written does not lose the answer or the expiry: after restart the approval still runs (or the expired one still does not), a second answer is refused, and exactly one settlement receipt exists. A tampered receipt file is refused on restart.
- **Workflow scope.** The approved run goes through. An extra recipient, other channel, edited workflow version, extra step type, raised level or raised message limit is held with exactly one refusal receipt, even after a repeat sweep. Nothing runs without an approved scope. The message limit counts per run, over every sweep, from the send receipts already written: a third message staged after the first sweep is refused, and a twin that counts per sweep must be caught.
- **External text privacy.** A normal request puts one payload on the wire with no planted name, phone, email, address, ID or account number and no unrequested field. Unknown personal data hidden in free text, or a pseudonymiser that is down, puts 0 payloads on the wire and leaves one blocked receipt each, with no personal data in any receipt.
- **Candidate isolation.** Declared file, network and environment work reaches the enforcer and nothing else does: an outside file, a `..` path, a write into a read-only folder, an undeclared host and two undeclared variables (one secret-like) are all refused, each with one receipt that holds no path, host, name or content. With no enforcer, or one that cannot start, nothing runs and one receipt says why. An enforcer that dies mid-run stops the run and the run is not closed as clean. The enforcer is stopped exactly once, also when the run is dropped.

## Status

Live as library tests with fakes. Nothing here sends, pays or calls a model. For candidate isolation (`T-PL-901`), Hans decided on 2026-12-21 (`KEP-19`) that the real enforcer is a WASI runtime via `wasmtime` (not an OS-level sandbox), tracked for implementation in `T-PL-904`; this suite uses a fake enforcer only, so it does not prove isolation by itself. `T-PL-904` built the real enforcer (feature `wasi-enforcer`) with its own suite in `crates/reeve-verify/tests/isolation_wasi.rs`, including a planted twin that grants too much and must fail it; it ran on one macOS machine only [AWAITING DATA: Linux and Windows results], so untrusted execution stays disabled.
