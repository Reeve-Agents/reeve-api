# Assets backlog

Feature-level tasks for the AS area (numbers 001 to 099). The 3D spike T-AS-700 is in [platform-backlog.md](../platform/platform-backlog.md) (700 to 799). Format and statuses: [backlog index](../backlog-index.md). Feature detail: [AS.md](AS.md).

"Done when" is a check another agent can run. Model and generator calls in every test are mocked, and no test spends money.

| ID | Element | Task | Done when | Ref | Owner | Status |
|---|---|---|---|---|---|---|
| T-AS-001 | F-AS-01 | Accept an owner photo with type, size and content checks | Test: a 3 MB photo is accepted and the original is stored byte for byte; a file renamed to .jpg that is not an image, a 30 MB file and a file with a script inside are each refused with a plain reason | SEQ-AS-01 | Unassigned | TODO |
| T-AS-002 | F-AS-01 | Crop, resize and overlay text and logo from the brand kit | Test: one photo produces the 3 sizes in the size table; the overlay text is the approved text; the original is unchanged | SEQ-AS-01 | Unassigned | TODO |
| T-AS-003 | F-AS-01 | Hold an image whose text or price differs from the record | Test: an image saying Rp1.200.000 when the record says Rp1.500.000 is held and never reaches the approval screen; a matching one passes | SEQ-AS-01 | Unassigned | TODO |
| T-AS-004 | F-AS-01 | Approval before posting, with undo window | Test: with no answer nothing is posted and a receipt says so; after approval the post waits in the outbox and an undo inside the window removes it | SEQ-AS-01 | Unassigned | TODO |
| T-AS-005 | F-AS-02 | Accept clips with length, size and rights checks | Test: a 20 second clip is accepted; a clip over the limit is refused with the limit in words; a clip marked rights unknown is held until the owner confirms | SEQ-AS-02 | Unassigned | TODO |
| T-AS-006 | F-AS-02 | Assemble a video from clips and the content plan | Test: 3 clips and a plan with 5 scenes produce one video whose scene count and seconds match the plan (`packages/crew/src/konten.ts:64`); processing past the time limit stops and keeps the originals | SEQ-AS-02 | Unassigned | TODO |
| T-AS-007 | F-AS-02 | Generated clip needs a price and approval, and obeys the cap | Test: the price in rupiah is shown before any call; with the cap at Rp0 the call is refused and the generator mock is called 0 times; a generated clip carries the AI label | SEQ-AS-02 | Unassigned | TODO |
| T-AS-008 | F-AS-02 | Video stays a draft until approved | Test: an unapproved video is never sent to a connector (0 calls); the default after no answer is a draft | SEQ-AS-02 | Unassigned | TODO |
| T-AS-009 | F-AS-03 | Check an uploaded glTF before it is stored | Test: a valid sample is accepted; a file over the size limit, a file over the part limit and a file that links to an outside address are each refused and the link is never fetched | SEQ-AS-03 | Unassigned | TODO |
| T-AS-010 | F-AS-03 | Private first, shown only after approval, labelled illustration | Test: a new model is visible only to the owner; the listing shows it only after the answer show it; the listing text says illustration | SEQ-AS-03 | Unassigned | TODO |
| T-AS-011 | F-AS-03 | Still picture on a device that cannot render | Test with a stub that reports no GPU: the listing shows the still picture and no error message with technical words | SEQ-AS-03 | Unassigned | TODO |
| T-AS-012 | F-AS-03 | Export the model as glTF | Test: export then re-import gives the same part count; an export of a refused file is itself refused. Depends on the spike result in T-AS-700 | SEQ-AS-03 | Unassigned | TODO |
| T-AS-013 | F-AS-04 | Draft the site from records and the brand kit | Test: a record set of 3 rooms makes a 4 page draft; every price on it equals the record; a missing fact shows `[AWAITING DATA: ...]` and the draft cannot be approved | SEQ-AS-04 | Unassigned | TODO |
| T-AS-014 | F-AS-04 | Check every claim before approval | Test: a draft with an invented discount, a superlative without evidence and a halal claim without a certificate is held with all 3 named; a clean draft passes (BR-012) | SEQ-AS-04 | Unassigned | TODO |
| T-AS-015 | F-AS-04 | Publish only the approved version, once | Test: change one word after approval and publish; the publish is refused and a new summary is shown; the same approved version published twice makes 1 connector call | SEQ-AS-04 | Unassigned | TODO |
| T-AS-016 | F-AS-04 | Hosting cost and address stay at Rp0 until Hans decides | Test: a plan with a paid host or domain is refused before any call with a message that names the cost; a free address plan passes. Blocked on [AWAITING DECISION: hosting choice] | SEQ-AS-04 | Unassigned | TODO |
| T-AS-017 | F-AS-04 | Take the site offline and keep the previous version | Test: take offline, then publish the previous version again; the content is identical to the earlier approved one | SEQ-AS-04 | Unassigned | TODO |
| T-AS-018 | F-AS-05 | Store a brand kit with versions | Test: save kit 1, change a colour, save kit 2; both versions are readable and the receipt shows who changed what | SEQ-AS-05 | Unassigned | TODO |
| T-AS-019 | F-AS-05 | Check the logo file and the colour contrast | Test: an unsafe or oversized logo is refused; a colour pair with contrast below the readable limit is flagged with a plain suggestion | SEQ-AS-05 | Unassigned | TODO |
| T-AS-020 | F-AS-05 | Every asset feature reads the current kit, old assets stay as approved | Test: change the kit after an image was approved; the approved image is byte for byte the same and a new image uses the new colours | SEQ-AS-05 | Unassigned | TODO |
| T-AS-021 | F-AS-05 | Tone words reach the Validator, forbidden claims stay forbidden | Test: a tone that says "always say the cheapest" does not let the claim pass the Validator; the post is held (BR-012) | SEQ-AS-05 | Unassigned | TODO |

## Already exists (no new task)

| What | Where |
|---|---|
| Text plan, script, caption and scene list for a post | `packages/crew/src/konten.ts:58` |
| Owner approval before a post is published (stub connector) | `packages/crew/src/konten.ts:153`, `packages/crew/src/kos.ts:99` |
| Autonomy class for daily content | `packages/crew/src/ladder.ts:25` |
| AI label text | `packages/crew/src/validator.ts:24` |
| Outbox with undo window | `packages/crew/src/outbox.ts:60` |
| 3D model spike | T-AS-700 in [platform-backlog.md](../platform/platform-backlog.md) |
