# Product direction (2026-12-20)

Decided by Hans on 2026-12-20. Logged in [decisions](../status/decisions.md).

## What changed

| Before | From 2026-12-20 |
|---|---|
| Hult Prize first; development only where it helps the pitch | Finish Reeve development first. Switch to Hult work about 5 days before its deadline (assumed 2027-01-10 for the early bird, `[AWAITING DECISION: confirm the switch date]`) |
| Feature work driven by the demo | Everything declared from scratch in this pack, then built against its backlogs |
| TypeScript server and web app | Rust as the foundation for server, desktop, mobile and web, using existing frameworks |
| Departments on top of the crew (ADR-0004) | Same idea, now inside a general automation platform: any business task can be a workflow |

## In one line

Reeve is a bigger, friendlier workflow automation platform in which AI agents build, check and run the automations themselves, while the owner only makes business decisions.

## What that means

- **Like a node-based automation tool, but the agent does the wiring.** The owner says what they want in plain words. An agent turns it into a workflow (triggers, steps, conditions, connectors). Another agent checks it. The owner approves. The runtime runs it and records every step.
- **Any business task.** Marketing and finance are first, but the same engine must handle a website, a product photo shoot, a 3D product model, a stock count or a supplier order. Connectors decide reach, so the connector catalogue is large and grows.
- **The owner never has to be technical.** The default view of a workflow is a short recipe ("When a new order arrives, Reeve checks stock, drafts the invoice, and asks you before sending"). The node canvas exists for those who want it, never as the only way.
- **Trust is built in.** Maker-checker, planted-defect tests, the autonomy ladder, undo windows and the receipt ledger stay. They are what makes this different from a chatbot that clicks buttons.

## Foundation choices (to be settled in ADR-0006)

| Layer | Direction | Candidates to compare |
|---|---|---|
| Server | Rust, async | axum on tokio, sqlx |
| Desktop and mobile | Rust native where possible, small memory footprint | Dioxus, Tauri 2 |
| Web | Same UI code as desktop where possible | Dioxus web, Leptos |
| Workflow canvas | Optional view, not the default | A Rust node editor, or a web canvas inside the app |
| Sandbox for generated code | Isolated, outbound network denied | wasmtime or Extism, next to the existing microVM sandbox |
| Agent tools | Model Context Protocol | An official Rust MCP SDK |
| Graph and jobs | Durable, resumable runs | petgraph; a Postgres-backed job queue |
| 3D and media | Rust graphics stack | Bevy or wgpu with glTF assets |

Rules for the move:

- Use existing frameworks; nothing from scratch.
- The TypeScript system stays the reference. A Rust part replaces a TypeScript part only after it passes the same Auditor suites and tests (strangler pattern).
- Memory budget: the desktop app must run on an entry-level laptop. `[AWAITING DATA: measured idle RAM of the candidate shells]`.

## Sources used for patterns

- Workflow tools with node graphs, triggers, credentials and execution logs: patterns only, described in our own words. n8n-io/n8n is under the Sustainable Use License, so no code is copied.
- Public MIT collections of workflow files may be used as data (for example to rank which connectors matter most), with the source and license named where used.
- Rust references Hans shared: danieldaeschle/rusty-teams (a light Rust desktop client, as a model for a small, fast app shell), anthropics/rattle (a research preview, so for ideas only, not a dependency), and tokio-rs/axum (server framework).
