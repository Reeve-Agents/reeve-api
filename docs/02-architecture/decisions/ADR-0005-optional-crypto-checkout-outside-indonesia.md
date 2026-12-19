# ADR-0005: Optional crypto checkout outside Indonesia

- **Status:** Accepted
- **Date:** 2026-12-19
- **Decided by:** Hans

## Context
Indonesian users need ordinary rupiah payment rails. Bank Indonesia bars payment operators from processing crypto, and UU 7/2011 requires rupiah for transactions inside Indonesia, with an exception for international trade. Legal applicability and the proposed arrangement require review before any implementation; receiving crypto may require a foreign entity or a licensed foreign processor. The existing testnet proof anchor is separate from checkout.

## Options
| Option | Gain | Cost | Reversible? |
|---|---|---|---|
| A. Rupiah rails in Indonesia; optional licensed crypto checkout only in lawful foreign markets | Retains conventional payments and a potential global option | Legal and jurisdiction checks before any build | Yes, before implementation |
| B. Conventional payments everywhere | Simpler legal and operational scope | No optional crypto checkout | Yes |
| C. Crypto checkout for Indonesian users | None accepted | Conflicts with the owner decision and regulatory concerns | No |

## Decision
Option A is a roadmap item, not built now. Indonesian users pay only through regular rupiah rails, including QRIS, bank transfer and local payment gateways, and never see a crypto option. Outside Indonesia, offer regular global payments and, only where legal and through a licensed processor, an optional crypto or stablecoin checkout. Before any build, obtain legal review for each relevant jurisdiction and the proposed processing arrangement. Existing payment test-mode restrictions continue to apply.

Crypto also anchors the proof ledger on testnet under BR-010; that is not a payment. For the Hult pitch, present the verifiable ledger as a trust layer: "every payout leaves a permanent receipt anyone can check" is pitch framing, not a claim that testnet permanence or universal coverage is already guaranteed. Optional crypto checkout appears only on the global roadmap slide, never as the headline. This amends [ADR-0003](ADR-0003-crypto-for-proof-only.md), whose body remains historical.

## Consequences
- No crypto checkout is built or enabled by this decision.
- The roadmap requires legal review, a lawful jurisdiction and a licensed processor before implementation; a foreign entity or processor may be needed.
- Indonesian presentation and checkout exclude crypto. Testnet anchoring remains distinct and does not guarantee permanence.
- The Hult roadmap may mention the optional global checkout; trust and verifiable receipts remain the pitch focus.
