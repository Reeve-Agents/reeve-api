# Owner experience

Status: proposed. Design targets F-UX-01, F-UX-02, F-UX-03, F-UX-07, F-UX-08, F-UX-09 and F-DC-01 to F-DC-06. No screen in this document is a claim of implementation.

## Navigation

Home shows decisions waiting, money in and out when available, recent work and a pause-all control. Main navigation offers Home, Recipes, Decisions, Activity and Settings. Search and the agent conversation remain available from each area. Screens come in English and Indonesian, and the owner picks the language in Settings (Hans, 2026-12-20). English text keys in the code are the source; Indonesian is a translation of each key. An unknown balance is labelled unavailable, never zero.

A recipe is the default automation view: “When [event], Reeve does [action], and asks before [decision].” The owner can inspect each part, see the latest check, and review the exact version before approval. A node canvas is optional and never required for setup.

```text
Home                            [Pause all]
Decision waiting: review a draft [Open]
Money in: unavailable   Money out: unavailable
Recent work: draft prepared
[Recipes] [Decisions] [Activity] [Settings]
```

## Decision message

Each message has one question under 20 words, two to four action choices, exactly one recommendation and reason, impact, risk, cost in rupiah and minutes, deadline and safe default, undo terms and Explain first. Unknown values are explicitly unavailable. A recommendation is not an approval. The default must not initiate an irreversible or external action without explicit approval.

```text
Send this draft to the customer?
[Review draft] Recommended: check the wording first.
[Wait] [Explain first]
Impact: one customer may receive a message.
Risk: the details could be wrong. Cost: [awaiting data].
If unanswered: wait. Undo: unavailable after sending.
```

States: preparing, needs information, ready, awaiting owner, approval in progress, approved, scheduled, completed, refused, expired, cancelled, failed and outcome unknown. Explain first returns to the same decision; it does not act. A duplicate or stale response shows the current state. A failed or uncertain external action is not presented as sent. Show business impact, one next step and optional technical details.

Passkey approval names the exact action, target, amount when applicable and version before the device prompt. Cancellation, expiry, mismatch or verification failure leaves the action unapproved. The current department demo stub must not be labelled as a real passkey. Unknown completion requires reconciliation before retrying an external action.

## Inclusive, low-resource use

Use semantic controls, visible focus, keyboard and screen-reader operation, scalable text, sufficient contrast, reduced motion and non-colour status labels. Avoid fixed text widths and preserve meaning in both languages. Test translations with owners and include an explicit locale switch. Do not translate customer-authored messages without consent.

On constrained devices load lists in pages, defer heavy media and optional canvas, and preserve drafts across interruptions. Show progress, cancellation and retry without exposing technical error codes as the primary message. Actual RAM, size, performance and device budgets are [AWAITING DATA: measured targets and representative devices].

## Role review before acceptance

CEO: validate owner demand and retention. CTO: test shell resource budgets and offline failure modes. Product: test recipe comprehension. Security: reject spoofed decisions and replayed approvals. Operations: reconcile unknown outcomes. Finance: show measured cost before optional paid actions. Lay user: test comprehension without technical help.
