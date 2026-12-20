# DFD level 2

One diagram per level-1 process. Index is in [README.md](README.md). Level 0 and 1 are in [level-0-1.md](level-0-1.md). Labels like "3.2" are step numbers inside the diagram, not IDs. Examples use an invented boarding house (rent, late-payment reminders).

## DFD-2.1: Understand the goal

The owner gives a goal or an SOP. Code extracts what it can; the model only helps with wording; the owner is asked only about what is truly unknown.

```mermaid
flowchart TB
  Owner[Owner]
  Model[Model provider]
  D2[(D2 Business data)]
  D7[(D7 Usage)]
  P2(2 Build the workflow)
  P8(8 Tell and ask the owner)

  S11(1.1 Capture goal or SOP)
  S12(1.2 Pseudonymise text)
  S13(1.3 Extract facts and rules)
  S14(1.4 Find gaps and risks)
  S15(1.5 Draft questions)
  S16(1.6 Apply answers)
  S17(1.7 Write clarified spec)

  Owner -->|goal, SOP| S11
  S11 -->|raw text| S12
  S12 -->|pseudonymised text| S13
  D2 -->|memory, past answers| S13
  S13 <-->|pseudonymised text, drafts| Model
  S13 -->|facts, rules| S14
  S14 -->|gaps, risk class| S15
  S15 -->|question list| P8
  P8 -->|owner answers| S16
  S16 -->|new facts| D2
  S16 -->|updated facts| S17
  S14 -->|no gaps| S17
  S17 -->|clarified spec| P2
  S13 -->|model call record| D7
```

| Step | In plain words | Code or model | Failure |
|---|---|---|---|
| 1.1 | Take the goal as typed or spoken | Code | Empty text: ask again |
| 1.2 | Replace names and numbers before the model sees anything (BR-014) | Code | If it fails, nothing leaves Reeve |
| 1.3 | Pull out amounts, dates, who is involved | Model suggests, code checks | Model unavailable: fall back to simple parsing |
| 1.4 | Find what is missing or risky (money, personal data, outside parties) | Code | Unknown risk class: treat as high |
| 1.5 | Turn each gap into one decision message | Code, model writes words | More than 3 questions: ask the most important and queue the rest |
| 1.6 | Store answers as business memory | Code | Conflicting answer: ask once more |
| 1.7 | Write the spec the Builder will use | Code | No spec until gaps are closed or defaulted |

## DFD-2.2: Build the workflow

The Builder turns the spec into a graph and a draft version. It never sees the tests the Auditor writes.

```mermaid
flowchart TB
  Model[Model provider]
  D1[(D1 Workflows)]
  D2[(D2 Business data)]
  D7[(D7 Usage)]
  P1(1 Understand the goal)
  P3(3 Check the workflow)

  S21(2.1 Read spec and packs)
  S22(2.2 Pick pieces and triggers)
  S23(2.3 Lay out the graph)
  S24(2.4 Write step code)
  S25(2.5 Make the recipe view)
  S26(2.6 Save draft version)

  P1 -->|clarified spec| S21
  D2 -->|packs, examples| S21
  S21 -->|brief| S22
  S22 <-->|pseudonymised text, drafts| Model
  S22 -->|chosen pieces| S23
  S23 -->|graph| S24
  S24 -->|step code| S25
  S25 -->|graph, code, recipe| S26
  S26 -->|draft version with hash| D1
  S26 -->|draft ready| P3
  S22 -->|model call record| D7
```

| Step | In plain words | Failure |
|---|---|---|
| 2.1 | Read the spec and the rule pack the business already has | Missing pack: use the general pack and say so |
| 2.2 | Choose triggers, conditions, connectors | Needed connector not available: raise a message, never invent one |
| 2.3 | Draw the steps as a graph with named branches | Cycle without exit: refuse, fix |
| 2.4 | Write the code of each step | Code that cannot compile: retry up to the round cap |
| 2.5 | Write the recipe in plain words | Recipe and graph disagree: the graph wins and the recipe is rebuilt |
| 2.6 | Save with a content hash so approval can name the exact version | Save fails: nothing proceeds |

## DFD-2.3: Check the workflow

An independent Auditor writes tests, plants defects, and decides. Maker and checker never share a model session.

```mermaid
flowchart TB
  Model[Model provider]
  D1[(D1 Workflows)]
  D7[(D7 Usage)]
  P2(2 Build the workflow)
  P7(7 Record and prove)
  P8(8 Tell and ask the owner)

  S31(3.1 Load draft version)
  S32(3.2 Write tests)
  S33(3.3 Plant defects)
  S34(3.4 Run tests in the sandbox)
  S35(3.5 Score and decide)
  S36(3.6 Write findings)

  P2 -->|draft ready| S31
  D1 -->|draft version| S31
  S31 -->|version, spec| S32
  S32 <-->|pseudonymised text, test ideas| Model
  S32 -->|tests| S33
  S33 -->|mutants| S34
  S34 -->|results| S35
  S35 -->|verdict, score| S36
  S36 -->|tests, verdict| D1
  S36 -->|findings| P8
  S36 -->|verdict receipt| P7
  S35 -->|fix request| P2
  S32 -->|model call record| D7
```

| Step | In plain words | Failure |
|---|---|---|
| 3.1 | Load exactly the saved version | Hash mismatch: stop and raise |
| 3.2 | Write tests from the spec, not from the Builder's code | Weak tests: planted defects show it |
| 3.3 | Plant known defects to see if the tests catch them | Not all caught: verdict fails (minimum score is 1, `packages/auditor/src/index.ts:14`) |
| 3.4 | Run in the sandbox with no outside network (`packages/sandbox/src/index.ts:150`) | Sandbox down: no verdict, never a pass |
| 3.5 | Code decides pass or fail (`packages/auditor/src/index.ts:164`) | Fail: send back to the Builder, cap of 3 rounds |
| 3.6 | Write findings in plain words for the owner | Hidden findings are not allowed |

## DFD-2.4: Approve and activate

The owner approves one exact version. The ladder sets how much runs alone.

```mermaid
flowchart TB
  Owner[Owner]
  D1[(D1 Workflows)]
  D6[(D6 Accounts)]
  P7(7 Record and prove)
  P8(8 Tell and ask the owner)

  S41(4.1 Show what will change)
  S42(4.2 Ask for approval)
  S43(4.3 Check passkey and role)
  S44(4.4 Match exact version)
  S45(4.5 Set autonomy level)
  S46(4.6 Activate version)

  D1 -->|checked version| S41
  S41 -->|summary, risks| P8
  P8 -->|decision message| S42
  S42 -->|approval request| Owner
  Owner -->|passkey approval| S43
  D6 -->|passkey, role| S43
  S43 -->|signed approval| S44
  S44 -->|approved hash| S45
  S45 -->|level per action class| S46
  S46 -->|active version, ladder level| D1
  S46 -->|approval receipt| P7
```

| Step | In plain words | Failure |
|---|---|---|
| 4.1 | Describe the change: what it does, who it touches, what it costs | No summary: no approval offered |
| 4.2 | One question with a recommendation (P2) | Unanswered: version stays checked, nothing runs |
| 4.3 | Only the owner or an allowed role may approve | Wrong role: refuse |
| 4.4 | Approval is bound to the version hash | Version changed after approval: approval is void |
| 4.5 | Start at the lowest level that fits (BR-001) | None |
| 4.6 | Make it the active version; older ones stay for undo | Save fails: stay on the old version |

## DFD-2.5: Run the workflow

A trigger starts a run. The run reads, decides and proposes. It never writes to the outside itself.

```mermaid
flowchart TB
  Customer[Customer or supplier]
  Ext[External service]
  D1[(D1 Workflows)]
  D2[(D2 Business data)]
  D3[(D3 Runs)]
  D6[(D6 Accounts)]
  P6(6 Act through connectors)
  P7(7 Record and prove)
  P8(8 Tell and ask the owner)

  S51(5.1 Accept trigger)
  S52(5.2 Remove duplicates)
  S53(5.3 Check pause switch)
  S54(5.4 Load active version)
  S55(5.5 Read data)
  S56(5.6 Evaluate conditions)
  S57(5.7 Propose action)
  S58(5.8 Save step record)
  S59(5.9 Retry or wait)

  Customer -->|messages, forms| S51
  Ext -->|events, records| S51
  S51 -->|event with key| S52
  D3 -->|seen event keys| S52
  S52 -->|new event| S53
  D6 -->|pause switch| S53
  S53 -->|clear to run| S54
  D1 -->|active version| S54
  S54 -->|version| S55
  D2 -->|records| S55
  S55 -->|data| S56
  S56 -->|branch taken| S57
  S57 -->|proposed action| P6
  S57 -->|step result| S58
  S58 -->|run and step records| D3
  S58 -->|run done| P7
  S58 -->|failure| S59
  S59 -->|retry later| S55
  S59 -->|stuck or failed| P8
  S53 -->|paused| P8
```

| Step | In plain words | Failure |
|---|---|---|
| 5.1 | Accept a schedule tick, message, form, webhook or manual start | Unknown sender: ignore and record |
| 5.2 | The same event never runs twice (idempotency key) | Key store down: do not run |
| 5.3 | If the owner paused everything, nothing runs | Paused: tell the owner once, not every tick |
| 5.4 | Use the active version only | No active version: ignore the trigger |
| 5.5 | Read records and context | Data missing: mark the step failed |
| 5.6 | Code evaluates conditions; the model never decides | Unclear condition: treat as no match and record |
| 5.7 | Describe the action to take; do not take it | None |
| 5.8 | Save a step record before moving on | Save fails: stop the run |
| 5.9 | Retry with waits; after 3 failures a scheduled run pauses (BR-019) | Stuck: decision message |

## DFD-2.6: Act through connectors

Every outside action passes the same gates in the same order. Process 6 is the only way out of Reeve.

```mermaid
flowchart TB
  Owner[Owner]
  Customer[Customer or supplier]
  Ext[External service]
  Rail[Payment rail]
  D3[(D3 Runs)]
  D5[(D5 Actions)]
  D6[(D6 Accounts)]
  D7[(D7 Usage)]
  P5(5 Run the workflow)
  P7(7 Record and prove)
  P8(8 Tell and ask the owner)

  S61(6.1 Pin the tool)
  S62(6.2 Validate the draft)
  S63(6.3 Check cost and limits)
  S64(6.4 Apply the ladder)
  S65(6.5 Hold or queue)
  S66(6.6 Match approval to action)
  S67(6.7 Execute through connector)
  S68(6.8 Undo or confirm)

  P5 -->|proposed action| S61
  S61 -->|pinned tool call| S62
  S62 -->|checked draft| S63
  D7 -->|usage so far| S63
  S63 -->|within limits| S64
  D6 -->|pause switch, roles| S64
  S64 -->|level for this action| S65
  S65 -->|held action, outbox item| D5
  S65 -->|held action to decide| P8
  Owner -->|approve, decline, pause, run now| S66
  D5 -->|held and queued items| S66
  S66 -->|approved or due item| S67
  S67 <-->|tool calls, tool results| Ext
  S67 -->|messages| Customer
  S67 <-->|payment requests, events| Rail
  S67 -->|result| D3
  S67 -->|usage| D7
  S67 -->|action receipt| P7
  Owner -->|undo| S68
  S68 -->|state of item| D5
  S68 -->|undo receipt| P7
```

| Step | In plain words | Failure |
|---|---|---|
| 6.1 | Only tools named in the contract and unchanged since approval (BR-028, proposed) | Tool changed: refuse |
| 6.2 | Every message is checked by plain code (BR-012) | Fails: back to the draft, never sent |
| 6.3 | Cost checked before the call, in rupiah (BR-020, BR-023 proposed) | Over limit: stop and ask |
| 6.4 | The ladder decides: ask first, wait 10 minutes then send, or send (BR-001, BR-003) | Unknown action class: ask first |
| 6.5 | Hold or queue with an undo window | Store down: do not send |
| 6.6 | The approved text and the executed text must match (BR-026, BR-027, proposed) | Mismatch: refuse |
| 6.7 | The connector does the one narrow thing | Outside error: record, retry with the same key |
| 6.8 | Undo inside the window is real; any undo drops the class one level (BR-002) | Window passed: say so plainly |

## DFD-2.7: Record and prove

Everything that matters becomes a receipt in a hash chain. Roots are anchored. Reports hide names.

```mermaid
flowchart TB
  Anchor[Anchor chain]
  Verifier[Public verifier]
  D4[(D4 Ledger)]
  P3(3 Check the workflow)
  P4(4 Approve and activate)
  P5(5 Run the workflow)
  P6(6 Act through connectors)

  S71(7.1 Collect events)
  S72(7.2 Pseudonymise)
  S73(7.3 Build receipt)
  S74(7.4 Chain and save)
  S75(7.5 Build Merkle root)
  S76(7.6 Anchor on testnet)
  S77(7.7 Build public report)
  S78(7.8 Verify)

  P3 -->|verdict receipt| S71
  P4 -->|approval receipt| S71
  P5 -->|run done| S71
  P6 -->|action receipt| S71
  S71 -->|event| S72
  S72 -->|pseudonymised event| S73
  S73 -->|receipt| S74
  D4 -->|previous hash| S74
  S74 -->|chained entry| D4
  D4 -->|entries| S75
  S75 -->|root| S76
  S76 -->|Merkle root| Anchor
  Anchor -->|anchor proof| S76
  S76 -->|anchor entry| D4
  D4 -->|entries, proofs| S77
  S77 -->|public report| Verifier
  Verifier -->|verification request| S78
  D4 -->|entries| S78
  S78 -->|check result| Verifier
```

| Step | In plain words | Failure |
|---|---|---|
| 7.1 | Gather events from processes 3 to 6 | Missing event: gap is recorded |
| 7.2 | Names replaced before anything is public (BR-014) | Fails: do not save |
| 7.3 | Build a receipt with the hash of what happened (`packages/receipts/src/index.ts:28`) | None |
| 7.4 | Append to the chain; each entry holds the previous hash (BR-016) | Chain broken: alarm |
| 7.5 | Combine receipts into one root (`packages/receipts/src/index.ts:52`) | None |
| 7.6 | Send the root to a testnet only (BR-010) | Chain down: retry later, proof delayed |
| 7.7 | Public report with no names | Unverified claim: leave it out |
| 7.8 | A verifier can recompute and compare | Mismatch: the report says so |

## DFD-2.8: Tell and ask the owner

All talk to the owner goes through one door: the decision message (P2). Everything technical is handled by agents first.

```mermaid
flowchart TB
  Owner[Owner]
  Staff[Staff]
  Model[Model provider]
  D3[(D3 Runs)]
  D4[(D4 Ledger)]
  D5[(D5 Actions)]
  D7[(D7 Usage)]
  P1(1 Understand the goal)
  P3(3 Check the workflow)
  P4(4 Approve and activate)
  P5(5 Run the workflow)
  P6(6 Act through connectors)

  S81(8.1 Receive request to tell or ask)
  S82(8.2 Choose message type)
  S83(8.3 Render decision message)
  S84(8.4 Deliver)
  S85(8.5 Collect answer)
  S86(8.6 Apply default at deadline)
  S87(8.7 Build digest)
  S88(8.8 Answer owner questions)

  P1 -->|questions| S81
  P3 -->|findings| S81
  P4 -->|approval request| S81
  P5 -->|stuck, failed, paused| S81
  P6 -->|held action to decide| S81
  S81 -->|request| S82
  S82 -->|type, urgency| S83
  S83 <-->|pseudonymised text, wording| Model
  S83 -->|message| S84
  S84 -->|decision message| Owner
  S84 -->|task, held action| Staff
  Owner -->|answer| S85
  Staff -->|reply| S85
  S85 -->|answer| P1
  S85 -->|answer| P4
  S85 -->|answer| D5
  D5 -->|open items, deadlines| S86
  S86 -->|default applied| D5
  D3 -->|run history| S87
  D4 -->|receipts| S87
  S87 -->|digest| S84
  Owner -->|question| S88
  D3 -->|run history| S88
  D4 -->|receipts| S88
  S88 -->|plain explanation| Owner
  S83 -->|model call record| D7
```

| Step | In plain words | Failure |
|---|---|---|
| 8.1 | Accept a request from any process | Request without a recommendation: refused (format is F-DC-01) |
| 8.2 | Decide: urgent ask, approval, warning or digest line | Unknown type: treat as ask |
| 8.3 | One question under 20 words, 2 to 4 options, one recommendation, plain impact, "Explain first" present | Model wording fails the format check: use the template text |
| 8.4 | Send to the owner's channel; staff get only their tasks | Channel down: try the next one and record |
| 8.5 | Record the answer with who and when | Unclear answer: ask once more |
| 8.6 | When the deadline passes, apply the default and tell the owner | Default is "do nothing" for money and messages |
| 8.7 | Daily summary of what happened, in plain words | Nothing happened: one short line |
| 8.8 | Ask is read-only (BR-015) and explains any run | Unknown run: say so, never guess |

## Balance check

| Level 1 process | External flows in level 1 | Present in its level 2 diagram |
|---|---|---|
| 1 | goal, SOP, answers in; clarified spec out; model text both ways; facts to and from D2 | all present in DFD-2.1 |
| 2 | spec in; packs from D2; draft to D1; draft ready out; model text | all present in DFD-2.2 |
| 3 | draft from D1; tests and verdict to D1; findings to 8; receipt to 7; model usage | all present in DFD-2.3 |
| 4 | approval in; version and roles in; active version out; receipt out; request to 8 | all present in DFD-2.4 |
| 5 | customer and service events in; version, records, pause in; run records out; proposed action out; done and stuck out | all present in DFD-2.5 |
| 6 | proposed action in; owner commands in; connector, customer, rail both ways; D5, D3, D7 writes; receipt out; held action out | all present in DFD-2.6 |
| 7 | receipts in from 3, 4, 5, 6; anchor and verifier both ways; ledger reads and writes | all present in DFD-2.7 |
| 8 | requests in from 1, 3, 4, 5, 6; owner and staff both ways; model text; answers out | all present in DFD-2.8 |
