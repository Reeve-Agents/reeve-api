# Baseline harness (T-RD-002)

Dependency-free scripts that measure the built `reeve-web` bundle on synthetic data. Node 22 or newer.

- `mock-server.mjs <dist-dir> [port]`: serves `dist/` with an SPA fallback and gzip (level 9), and answers a tiny synthetic `/api` (one test owner, empty ledger, no rulebooks).
- `cdp.mjs`: minimal Chrome DevTools Protocol client.
- `measure.mjs`: opens a fresh tab per run with cache and service worker off and the web fonts blocked, then records cold start, download bytes, idle and peak memory and tap delay. Flags: `--cdp`, `--os mac|android`, `--input mouse|touch`, `--cpu N`, `--runs N`, `--url`, `--out file.json`. A run is redone when the app does not show its tab bar or fewer than 80 taps register.
- `raw/laptop-plain.json`, `raw/laptop-cpu4.json`: raw results quoted in `../baseline.md`.
