# Verification features (VF)

Detail for the features declared in [the catalogue](README.md). Tasks: [VF-backlog.md](VF-backlog.md). Sequences: [sequence/VF.md](../sequence/VF.md). Engine design: [threat-model.md](../engine/threat-model.md).

Examples are invented. Decision messages follow the P2 format in [principles](../principles.md#p2-one-decision-at-a-time-with-a-recommendation).

## F-VF-01 Independent Auditor with planted defects

- **Who:** Auditor checks what the Builder made. The Auditor never reads the Builder's reasoning, only the workflow and its tests.
- **Trigger:** every new or changed workflow version, before the owner can approve it.
- **Outcome:** a verdict in plain words ("passed 24 of 24 planted mistakes caught") or a list of what slipped through; the Builder gets up to 3 rounds to fix.
- **Data touched:** reads D1; writes D3 (audit run) and D4 (verdict receipt).
- **Failure cases:** a planted defect is not caught (verdict fails, shown to the owner), Auditor cannot run (version stays unapproved), Auditor and Builder disagree after 3 rounds (owner asked).
- **Decision messages:** "The checker found 1 mistake it could not get fixed. What now?" Options: keep the old version, ask me later, explain first. Recommend keep the old version; default: keep the old version; undo: none needed, nothing changed.
- **Today:** built (`packages/auditor/src/index.ts:14`, `:37`, `:164`), proven on the demo defect seeds only. Sequence SEQ-VF-01.

## F-VF-02 Message Validator before anything is sent

- **Who:** Validator, a code check with fixed rules (BR-012).
- **Trigger:** any draft message to a customer, tenant or supplier.
- **Outcome:** pass, or a list of broken rules (wrong amount, missing AI label, forbidden claim); a failed draft goes back to the Worker and is never sent.
- **Data touched:** reads D2 and D5; writes D4 (check receipt).
- **Failure cases:** rule unknown to the Validator (the draft is held), Worker fails twice (owner sees the held draft).
- **Decision messages:** "This draft failed the check twice. Edit it, skip it, or send nothing?" Recommend skip; default skip at the deadline; undo: none, nothing went out.
- **Today:** built (`packages/crew/src/validator.ts:71`). Sequence SEQ-VF-02.

## F-VF-03 Hash-chained receipt ledger

- **Who:** Ledger records; anyone with the file can check it.
- **Trigger:** every decision, approval, send, undo and check.
- **Outcome:** each receipt holds the hash of the one before it, so changing the past breaks the chain; positions (who did it) are on every receipt.
- **Data touched:** D4.
- **Failure cases:** disk write fails (the action waits; open decision "write first or best effort" in the engine backlog), chain broken (reported with the first bad receipt).
- **Decision messages:** "The record chain shows a break at receipt 88. Pause everything until you look?" Recommend pause; default pause; undo by resuming.
- **Today:** built (`packages/receipts/src/index.ts:28`, `:52`, `:210`). Sequence SEQ-VF-03.

## F-VF-04 Merkle root anchored on a testnet

- **Who:** Anchor writes one hash to a public test network (BR-010).
- **Trigger:** the owner or a schedule asks to anchor the day's receipts.
- **Outcome:** a proof that the day's records existed at that time, with a link to the public transaction; test network only, no real money.
- **Data touched:** reads D4; writes D4 (anchor receipt).
- **Failure cases:** the network is down (status "anchor pending", retried later, never blocks work), a wrong network is configured (refused).
- **Decision messages:** none; failure is shown as a status line, not a question.
- **Today:** built (`apps/api/src/app.ts:475`, `packages/anchor/src/index.ts:17`). Sequence SEQ-VF-04.

## F-VF-05 Public report anyone can verify

- **Who:** Public verifier (a customer, a funder, a regulator) with a share link; Owner creates the link (BR-017).
- **Trigger:** the owner shares a link, or a verifier opens it.
- **Outcome:** a page with the proofs and numbers and no names; the verifier can recompute the chain and the anchor.
- **Data touched:** reads D4; the share link stores only a hash.
- **Failure cases:** link revoked or expired (plain message), tampered file (shows which receipt fails).
- **Decision messages:** "Share a proof page for last month? It shows numbers, no names." Options: share 30 days, share 7 days, not now, explain first. Recommend 7 days; default not shared; undo: revoke the link.
- **Today:** built (`apps/api/src/app.ts:501`, `packages/crew/src/share.ts:13`). Sequence SEQ-VF-05.

## F-VF-06 Test suite per workflow version

- **Who:** Auditor writes the tests; code reruns them.
- **Trigger:** a version changes, or a connector or tool definition changes.
- **Outcome:** every version carries its own tests; a rerun that fails blocks approval and active runs of an unapproved version.
- **Data touched:** reads D1; writes D3 and D4.
- **Failure cases:** a test that depends on the clock or on outside data (marked flaky and excluded with a visible note), a tool definition changed (BR-028 (proposed), version needs a new approval).
- **Decision messages:** "A tool changed and 2 tests now fail. Keep the old version running?" Recommend yes; default yes; undo by approving the new version later.
- **Today:** partial (tests run at audit time; no rerun on connector change). Sequence SEQ-VF-06.

## F-VF-07 Pseudonyms before text leaves Reeve

- **Who:** code replaces names, phones and addresses with stable aliases (BR-014).
- **Trigger:** any text about a person that goes to a model or to a log.
- **Outcome:** the model sees "Penghuni A", never the real name; the real name returns only when a message goes to that person.
- **Data touched:** reads D2; the alias map stays inside Reeve.
- **Failure cases:** a name not in the map slips into free text (a scan catches it and blocks the call), alias collision (new alias).
- **Decision messages:** none to the owner; a block is a held draft (see F-VF-02).
- **Today:** built (`packages/crew/src/outbox.ts:79`, `packages/crew/src/crew.ts:189`). Sequence SEQ-VF-07.
