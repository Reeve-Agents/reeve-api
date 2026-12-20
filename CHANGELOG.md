# Changelog

All notable changes to reeve-api. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versions: SemVer.

## [Unreleased]

### Security
- Updated 15 packages in `package-lock.json` (patch and minor only) to clear all 9 `npm audit` advisories, 2 critical (`cross-spawn`, `vite`). No `package.json` change.

### Added
- `reeve-builder::context` (T-AG-801): a saved request now loads with the boarding-house words (room, tenant, rent), the due day, the usual rent and the two practice apps (tenant sheet and chat) without any setup. Only the pack and apps the owner declared are attached, a real (non-practice) app is refused, and the Builder sees the owner's pseudonym, never the owner ID. Stand-in pack and app lists sit behind two small traits until `reeve-packs` and `reeve-connectors` land.
- `reeve-workflow::copy` (T-WF-806, T-WF-800): every recipe step has a plain English and Indonesian name ("Check unpaid rooms", "Prepare reminder", "Ask before sending") in a fixed order, and the confirmed goal reads as one plain sentence such as "Three days before rent is due, Reeve drafts reminders to unpaid tenants and asks you before sending". A shared scan keeps technical words out, and a golden file pins the exact wording in both languages.
- New crate `crates/reeve-packs` (INC-1a W1-S7, T-DP-800 and T-DP-801 at AUDIT): the boarding-house pack loads all six rent-reminder check classes for audit process `BP-12.1` (wrong due date, wrong amount, wrong room, duplicate send, send before 08:00 WIB, send cap), and a plain-code verifier compares the amount, room label and due date in a draft with the synthetic records `K01` to `K10`. A test plants 5 wrong amounts and 5 wrong dates and blocks all 10 with the exact reason.
- `reeve-builder::gaps::rounds` (T-AG-804): the question loop stops as soon as When and Who are known, asks at most 3 questions in all, and says plainly when it stops at the limit. `reeve-builder::codegen::cards` (T-AG-808): turns a recipe into typed rule cards and a step list, byte for byte the same on every run (golden test).
- `reeve-verify::ledger_bridge`: the audit result (pass or fail, score 0 to 100, position `Auditor`) and the owner's decision (approved, declined or change requested, signed with the passkey credential) become receipts in the hash-chained ledger, both pointing at the version hash; personal data is held back before storing. The ledger body gains optional `score` and `position` on `receipt` and `outcome` on `approval` in both TypeScript and Rust; old entries keep their hashes, and an approval with no `outcome` still means approved. 8 Rust tests, a fixture chain checked by TypeScript and by `verify-ledger` (T-VF-811, T-VF-814, both at AUDIT).
- `reeve-control::p2_defs`: a named decision message (P2 format) for every ask-first step, such as "Send rent reminders?", with one plain question under 20 words, 2 to 4 options with exactly one recommended, impact, risk, cost, "Explain first", a safe default when nobody answers and an undo note; a check lists any step with no valid message. 6 unit tests (T-CT-801, at AUDIT).
- `reeve-verify::validator` (INC-1a W2, T-VF-816): the twelve fixed draft rules (health and safety claims, superlatives without proof, competitor names, halal, discounts, prices outside the catalogue, testimonials, missing AI label, length, foreign links, leaked ID, phone or card number) as plain Rust, with a 82-case parity test against the TypeScript Validator that must match on every rule id and message.
- Phone test pack (R&D): measured the web baseline in Chrome on the Android test phone (T-RD-002 filled, 7 runs), added `spikes/phone-android/measure.sh` for the app runs (cold start, memory, frame times over 80 taps, package size), built the Dioxus Android package (8.63 MiB), and recorded that the phone refused the test install so the Dioxus, Tauri and 3D phone rows wait for Hans.
- New crate `crates/reeve-builder`: a deterministic gap ranker that lists what an owner request still lacks (when, who, amount rule, done criteria, tone) with missing timing ahead of optional tone, and pure-Rust date math, unpaid filter and rupiah totals with 0 model calls and Rp0 AI spend; optional message wording uses a pseudonymised template or a Rp0-capped stub. 13 unit tests, 6 partial prompts checked (T-AG-803, T-AG-806, both at AUDIT).
- Two new Rust crates for INC-1a Wave 1 slice S2: `reeve-api::requests` saves an owner's automation request with owner ID, pseudonym and WIB timestamp and refuses empty or unattributed ones (T-AG-800); `reeve-control::limits` starts every message, money change and deletion at "ask" whatever the owner wrote, such as "send automatically without asking", and keeps that wish on record (T-CT-800, BR-001). 13 unit tests; both tasks are now at AUDIT.
- Auditor parity suite: 10 fixture chains (119 entries, five built by Rust and five by TypeScript) that both ledgers rebuild byte for byte, verify, and break the same way under any field change or swap (T-VF-852). T-VF-850, T-VF-851 and T-VF-852 are now at AUDIT.
- New crate `crates/reeve-verify` (INC-1a W1-S1): outside text is tagged as untrusted and sentences that give orders are removed (planted injection suite, 14 of 14); the Auditor payload check rejects any Builder note or reasoning field at any depth; real names, phones and units become stable aliases before a model call, the real name returns only to its own recipient, and an egress canary blocks any leak (10 planted values across 20 prompts, 20 of 20 blocked). Plain code, no model call (T-VF-800, T-VF-802, T-VF-817).
- INC-1 scenario run in `crates/reeve-receipts`: a mock run of invoice reminders writes a receipt for every step with aliases only, stops sending when the ledger fails, and is verified by both the Rust and TypeScript ledgers from one fixture (T-VF-850, T-VF-851).
- Privacy gate in `crates/reeve-receipts`: a receipt that holds a real name, email, phone, ID or card number is refused before it is stored or sent; a test plants 10 such strings and catches 10 of 10 (T-VF-850).
- New ledger kind `lifecycle` (schedule start or skip, validator pass or fail, outbox stage or undo) in `packages/receipts` and `crates/reeve-receipts`, with parity vectors and a regenerated 20-entry fixture (T-VF-850).
- First Rust crate, `crates/reeve-receipts`: the receipt ledger with the same canonical JSON and SHA-256 chain as `packages/receipts`, a write-ahead append that sends 0 times when the write fails, and a `verify-ledger` command. A 20-receipt chain built by Rust passes the Rust and TypeScript verifiers; CI now runs `cargo test` (T-VF-851, T-VF-852; T-VF-850 started). The TypeScript ledger stays the reference.
- Documentation hub under `docs/` (summary, business rules BR-001 to BR-030, architecture and ADRs, module cards, data, AI, runbooks, status).
- `CLAUDE.md` and `AGENTS.md` with the working rules.
- `npm run check`: docs links and code references, docs freshness, business rules, env names, secrets, tracker evidence.
- Opt-in pre-commit hook (`npm run hooks:install`).
- Tests carry the rule they prove (`BR-003: ...`); new tests for BR-008, BR-009 and BR-019; `check-business-rules` maps every rule to a test, a marker or another repo.

### Changed
- A send now waits until its receipt is stored in the hosted ledger. If the store fails, the run pauses with "Reeve could not record this. Paused.", nothing is sent, and held actions go out in order after recovery (BL-018, D-09).
- A send that may have gone out just before a crash is not sent a second time on replay. Payment invoices carry an idempotency key (test mode only); for messages and email Reeve asks "Was this already sent?" and waits for the owner (BL-019).
- `docs/ARCHITECTURE.md`, `docs/BROKER.md`, `docs/PACKS.md` moved into the hub.

## History before this file

Earlier work is recorded in the git history and the README status table. The API is live on CreateOS and the Meko demo was seeded on 2026-11-23.
