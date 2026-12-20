# Sequence backlog

Sequence conventions and cross-area sequences (numbers 300 to 399). Format and statuses: [backlog index](../backlog-index.md). Conventions: [README.md](README.md).

The code area in an ID is the area of the element served. "Done when" is a check another agent can run.

| ID | Element | Task | Done when | Ref | Owner | Status |
|---|---|---|---|---|---|---|
| T-DC-300 | Sequence README | Check that every SEQ ID has a heading and a diagram | A script (added to `check-design`) fails when an index row has no `sequenceDiagram` section with the same ID; run on the 30 sequences | SEQ-WF-01 | Unassigned | TODO |
| T-DC-301 | Sequence README | Check that participants in diagrams are in the README list | The script lists any participant outside the README table and exits 1; run on all sequence files | SEQ-WF-01 | Unassigned | TODO |
| T-WF-300 | F-WF-05 | Cross-area sequence: goal to running workflow (SEQ-AG-02, SEQ-WF-05, SEQ-CT-01) | One diagram in this folder with Owner, Orchestrator, Builder, Auditor, Runtime; every arrow to the Owner names a decision message | SEQ-AG-02, SEQ-WF-05, SEQ-CT-01 | Unassigned | TODO |
| T-VF-300 | F-VF-03 | Cross-area sequence: chain break to global pause (SEQ-VF-03, SEQ-CT-04) | One diagram with Ledger, Runtime, Owner; the default after the deadline is pause | SEQ-VF-03, SEQ-CT-04 | Unassigned | TODO |
| T-CT-300 | F-CT-07 | Cross-area sequence: held action to approved send (SEQ-CT-07, SEQ-CT-03, SEQ-CT-01) | One diagram with Runtime, Owner, Connector, Ledger; the approval is tied to the held summary | SEQ-CT-07, SEQ-CT-03, SEQ-CT-01 | Unassigned | TODO |
| T-CT-301 | F-CT-05 | Cross-area sequence: payment in test mode with a spend limit | One diagram with Owner, Runtime, Payment rail, Ledger; a Rp0 cap and a refusal path are shown | SEQ-CT-05 | Unassigned | TODO |
| T-DC-302 | Sequence README | Keep one sequence per feature: every F-ID in a catalogue area has a SEQ | The script lists any F-ID with no SEQ of the same area and number; exits 0 for WF, AG, VF, CT | SEQ-WF-01 | Unassigned | TODO |
