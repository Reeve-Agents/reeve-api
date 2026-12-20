# ADR-0006: Rust application foundation

- **Status:** Proposed
- **Date:** 2026-12-20
- **Decided by:** [AWAITING DECISION: Hans]

## Context

Reeve needs an accessible web, desktop and mobile experience that works on entry-level devices. Rust is the intended shared foundation, but its use alone does not prove small size, low memory use, native controls or accessibility. The existing TypeScript system remains the reference until the corresponding Rust implementation passes the same independent Auditor suites. Migrate one capability at a time, preserve rollback, and do not switch a capability on claims of parity alone.

## Options

| Option | Gain | Cost | Reversible? |
|---|---|---|---|
| A. Dioxus UI with shared Rust core | One Rust-oriented UI across web, desktop and mobile | Webview and experimental native renderer need device and accessibility tests | Yes, before adoption |
| B. Tauri 2 shells with web UI and Rust core | Reuse web skills and platform webviews across desktop and mobile | UI and Rust remain separate; webview versions vary by device | Yes, before adoption |
| C. Leptos web UI with a separate desktop and mobile shell | Rust web UI with server and browser rendering | Extra shell integration and mobile validation | Yes, before adoption |
| D. Keep TypeScript UI and add Rust core selectively | Lowest immediate migration risk | Two languages and separate UI maintenance | Yes |

[Dioxus](https://github.com/DioxusLabs/dioxus) describes web, desktop and mobile support and an experimental native renderer; it is MIT OR Apache-2.0. [Tauri](https://github.com/tauri-apps/tauri) supports desktop and mobile shells; its [webview documentation](https://tauri.app/reference/webview-versions/) explains that the device supplies the webview. [Leptos](https://github.com/leptos-rs/leptos) targets web applications. Review each pinned release, its full dependency licences and maintenance before adoption; current repository activity does not guarantee future support. A webview shell is not proof of native widgets.

## Recommendation

Prototype A first against B as a control. Retain D as the delivery fallback while Rust is evaluated; do not replace a working feature until its corresponding Auditor suites pass. Make no production framework commitment until the spike has measured device performance, accessibility and platform-specific authentication. A recommendation to prototype is not acceptance of this ADR.

## Spike and decision gates

Build the same small recipe list, decision card, local draft and passkey integration on each candidate. Use only synthetic data and mock services. Record exact versions, compiler options, operating system, hardware, screen reader, build commands, sample size and raw results. Measure a cold start, idle and peak resident memory after the same repeated interactions, installed size, download size and responsiveness on representative low-end Android and desktop devices, as well as browser delivery. Include platform webview memory and dependencies, not just the Rust executable. Repeat runs and report variability. Validate keyboard, large text, screen reader, offline restart and recovery.

- Target device and memory ceiling: [AWAITING DATA: Hans selects representative devices and measured baseline].
- Pass mark for idle and peak memory: [AWAITING DATA: measured baseline and agreed numeric ceilings per device].
- Pass mark for installed and download size: [AWAITING DATA: measured baseline and agreed numeric ceilings per platform].
- Pass mark for cold start and interaction delay: [AWAITING DATA: baseline and agreed numeric thresholds].
- Passkey, accessibility, offline recovery and Auditor parity: all must pass their documented acceptance tests; failures block migration.
- Results, licences and maintenance review: [AWAITING DATA: spike evidence]. No candidate passes on an unmeasured threshold.

## Consequences

The spike needs development time and representative devices. Shared core logic still needs platform integration and independent tests. Keep security decisions and approvals on trusted boundaries, not only in the UI. The cost of store distribution and device testing is [AWAITING DATA: actual cost]; no paid service is authorised by this proposal.

## Decision message for Hans

**Question:** Which app foundation should Reeve test first?

**Recommended:** Test Dioxus against Tauri on real entry-level devices.

- **Test both:** Compare memory, app size and accessibility before choosing. Impact: delays the framework decision while reducing guesswork. Cost: [AWAITING DATA: team time and device availability].
- **Keep the current UI:** Continue delivery now and defer Rust UI comparison. Impact: two-language maintenance may continue.
- **Explain first:** See the spike plan and its unmeasured limits.

If unanswered, keep the current system and make no framework commitment. This prototype decision is reversible before adoption.
