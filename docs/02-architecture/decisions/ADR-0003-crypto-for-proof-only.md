# ADR-0003: Crypto for proof only, never payment

- **Status:** Accepted, amended by [ADR-0005](ADR-0005-optional-crypto-checkout-outside-indonesia.md)
- **Date:** 2026-12-18 (recorded; the rule predates it)
- **Decided by:** Hans

## Context
Reeve wants records nobody can quietly rewrite. A public chain can hold a hash for almost no cost. Crypto payments for Indonesian users are not an option, and the Hult Prize audience reacts badly to crypto.

## Options
| Option | Gain | Cost | Reversible? |
|---|---|---|---|
| A. Anchor Merkle roots on a testnet; payments through regulated rails | Public proof at zero cost; no payment risk | Testnet is not permanent | Yes |
| B. No chain; signed ledger only | Simplest | Proof depends on trusting Reeve | Yes |
| C. Crypto payments | None for our users | Legal risk | No |

## Decision
Option A. Zero-value self-transaction with "REEVE1" + root + count, on `monad-testnet` or `base-sepolia`: `packages/anchor/src/index.ts:8`. BR-010.

## Consequences
- Crypto is never mentioned in the Hult deck; the proof is described as "a public timestamp".
- A mainnet anchor would be a new cost and needs Hans's approval.
