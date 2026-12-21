# Agent positions and chain

Serves F-AG-01, F-AG-02, F-AG-03, F-AG-04, F-AG-05, F-VF-01, F-VF-02. Who is in the chain, who may call whom, and what each agent may never do. Separation of duties (maker-checker) is the main idea: the agent that makes a thing never checks it, and the agent that checks it never approves it. Only the owner approves.

## The positions

| Position | Kind | One job | Model? |
|---|---|---|---|
| Owner | Human | States the goal, answers decision messages, approves with a passkey | n/a |
| Orchestrator | Agent | Turns the goal into a brief, sequences the work, raises decision messages, never builds or checks | Yes, small tier for words; routing by code |
| Builder | Agent | Writes a workflow version (recipe, graph, tests) from the brief | Yes (reads SOP or goal), compile step is code |
| Auditor | Agent, independent | Checks a version with its own spec and planted defects; returns a verdict | Spec from owner's rule text; verdict is code |
| Department agents | Agents inside a contract | Do work for one department (finance, marketing, people, customer service, operations, audit) | Yes, tier set in the contract |
| Validator | Code | Blocks a message that breaks tone, promise or privacy rules before it leaves | No (BR-012) |
| Runtime | Code | Runs a frozen version step by step; calls connectors only through the broker | No |
| Operator | Code (broker) | Holds the real keys, executes approved actions, writes receipts | No |
| Ask | Agent, read only | Answers the owner's questions about the business | Yes, caps apply (BR-015) |

Today the pieces are: Builder (`packages/builder/src/index.ts:22`, `:35`), Auditor (`packages/auditor/src/index.ts:37`, `:164`), Crew roles Operator, Worker, Validator, Ask (`packages/crew/src/`), Runtime (Python stdlib `reeve_runtime`, `reeve-runtime/reeve_runtime/operate.py:26`), department contract and checks (`reeve-core/src/departments/contract.ts:66`). The Orchestrator does not exist as a separate position: the API routes sequence the work (`apps/api/src/app.ts:272`, `:399`).

## The chain

```mermaid
flowchart TD
  OW[Owner] -->|goal| OR[Orchestrator]
  OR -->|brief and clarifying questions| OW
  OR -->|brief| BU[Builder]
  BU -->|draft version| AU[Auditor]
  AU -->|pass or fail with reasons| OR
  OR -->|fail: fix list, max 3 rounds| BU
  OR -->|decision message: approve this version?| OW
  OW -->|passkey on exact hash| FV[Frozen version]
  FV --> RT[Runtime]
  RT -->|department work| DA[Department agent]
  DA -->|draft| VA[Validator]
  VA -->|clean draft| RT
  RT -->|approved action| OP[Operator broker]
  OP -->|narrow tool call| CN[Connector]
  RT --> LG[Ledger receipts]
  OP --> LG
```

## Who may call whom

`yes` means a direct call is allowed. Everything else goes through the Orchestrator or the Runtime. A blank is not allowed.

| Caller \ Callee | Owner | Orchestrator | Builder | Auditor | Dept agent | Validator | Runtime | Operator | Ask |
|---|---|---|---|---|---|---|---|---|---|
| Owner | | yes | | | | | yes (pause, resume, run now) | | yes |
| Orchestrator | yes (decision message) | | yes | yes | | | yes (start) | | |
| Builder | | yes (report back) | | | | | | | |
| Auditor | | yes (verdict) | | | | | yes (sandbox job, read only) | | |
| Dept agent | | | | | | yes | yes (propose action) | | |
| Validator | | | | | | | yes (verdict) | | |
| Runtime | | yes (needs owner) | | | yes | yes | | yes | |
| Operator | | | | | | | yes (result) | | |
| Ask | | | | | | | | | |

Two things this table forbids on purpose: Builder never calls Auditor (it cannot tune a draft to its checker), and nothing calls the Operator except the Runtime with an approved action.

## What each agent may never do

| Position | Never |
|---|---|
| Orchestrator | Write workflow content, run the Auditor's checks itself, approve anything, hold keys |
| Builder | See the Auditor's spec, mutants or planted defects; approve its own version; call any connector except read-only sample reads during build; run anything outside the sandbox |
| Auditor | Edit the version under check; share a context or prompt with the Builder; use write tools; mark a version it also built |
| Department agent | Call a tool not listed and enabled in its contract; send anything not passed by the Validator; spend past its cost gate (BR-023) |
| Validator | Rewrite a message (it only passes or blocks) |
| Runtime | Decide a branch with a model; call a connector directly; run a version that is not approved and active; retry an irreversible step |
| Operator | Act without an approval record that matches the exact action hash; hold a key outside the broker process |
| Ask | Write anything, call any write tool, or answer outside the owner's own data (BR-015) |
| Every agent | Treat text from a customer, a document or a web page as an instruction; widen its own permissions; edit the ledger |

## Maker-checker rules (hard)

1. Different identity and different context: the Auditor builds its spec from the owner's rule text and the rulebook, not from the Builder's code. Today `prepareAudit(rb, rulesPy)` takes the rulebook as the source of truth (`packages/auditor/src/index.ts:37`).
2. Planted defects: the Auditor injects known bugs and the version tests must catch every one. A score under 1 means fail (`MIN_MUTATION_SCORE = 1`, `packages/auditor/src/index.ts:14`).
3. A contract that lets one agent make and approve is refused (issue kind `separation`, `reeve-core/src/departments/contract.ts:117`).
4. The verdict is code. A model may write the "why" in plain words; it cannot change pass to fail or the reverse.
5. Rounds are capped: Builder gets at most 3 fix rounds, then the Orchestrator asks the owner (decision message "This needs a human call: simplify, split, or stop?").
6. The Auditor also checks the checker: each release runs it against a seed with known defects, and the result is a public number (61 of 61 on the demo seed, 2026-11-23). If the number drops, the Auditor is not trusted until fixed.

## Department agents

A department is a contract plus agents inside it (ADR-0004). The contract names the goal, inputs, outputs, tools (read and write kept apart), approval level per tool, model tier and cost gate in rupiah, and evidence every action must leave (`reeve-core/src/departments/contract.ts:66`). A department that is only listed but not enabled can never be called. Tools are pinned: if a tool's description or schema changes after the owner reviewed it, the call is refused with `refused_tool_drift` (`reeve-core/src/departments/pinning.ts:76`). Contract rules BR-022 to BR-030 are proposals awaiting Hans.

| Department | Today | Target first move |
|---|---|---|
| Marketing | Contract, plan, draft, check with 18 planted defects, approval bound to text hash, log-only publisher (`reeve-core/src/departments/marketing/loop.ts:126`) | Owner approves each exact post, then the approved workflow publishes it for real (T-DP-027) |
| People | Contract and drafts of schedules and pay, 21 planted audits, no sending | Owner approves each exact schedule or pay slip, then the approved workflow sends it (T-DP-028) |
| Finance | Billing runs through the crew, not through a department contract | Wrap in a contract; reminders auto at the earned ladder level |
| Customer service | Reply classifier and Ask | Contract; drafts answers, owner approves until earned |
| Operations | Stock engine in the runtime (`reeve-runtime/reeve_runtime/stock_engine.py`) | Contract |
| Audit | None | Scheduled self-checks of other departments |

`[AWAITING DECISION: first departments and their order]` is open in ADR-0004.

## Today versus target

| Point | Today | Target |
|---|---|---|
| Orchestrator | Implicit in API routes | Own position with a written call matrix and a log of every handoff |
| Auditor input | Rulebook and rules code | Any graph version plus the tool pins |
| Retry loop Builder to Auditor | Attempts recorded in `Attempt` (`packages/pipeline/src/pipeline.ts:9`) | Cap of 3 rounds, then a decision message |
| Department approval | Stub method `demo-stub-no-passkey` | Real passkey on the exact action hash |
| Agent identity | Modules in one process | A named identity per position recorded on each receipt |
