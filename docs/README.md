# Reeve documentation hub

This folder is the single source of truth for all 8 Reeve repos. The other repos keep only a short `docs/README.md` that points here. Read `CLAUDE.md` (identical in every repo) first, then the decision queue at the top of [status/tracker.md](status/tracker.md).

Checked against code: 2026-12-18 @ 13b85c9.

## Map

| Folder | What is in it | Start with |
|---|---|---|
| `00-summary/` | What Reeve is, for whom, and the words we use | [vision-and-problem.md](00-summary/vision-and-problem.md), [glossary.md](00-summary/glossary.md) |
| `01-business/` | Business rules (BR-001...), user flows, metrics. Owned by Hans | [business-rules.md](01-business/business-rules.md) |
| `02-architecture/` | System overview, security, decisions (ADR) | [system-overview.md](02-architecture/system-overview.md) |
| `03-modules/` | One card per package and app | [03-modules/README.md](03-modules/README.md) |
| `04-data/` | Tables, storage, migration log | [schema.md](04-data/schema.md) |
| `05-ai/` | Models, cost caps, AI safety, prompts, evaluation | [safety.md](05-ai/safety.md) |
| `06-design/` | Design pack: vision, stakeholders, features, processes, DFD, sequences, engine, connectors, screens, platform, backlogs | [README.md](06-design/README.md) |
| `runbooks/` | Deploy, release, rollback, [worker checks](runbooks/worker-checks.md) | [deploy.md](runbooks/deploy.md) |
| `status/` | Tracker, backlog, decision log, assumptions, E2E log, reports | [tracker.md](status/tracker.md) |
| `../CHANGELOG.md` | What changed per version | [CHANGELOG](../CHANGELOG.md) |

## Where each repo is documented

| Repo | Card |
|---|---|
| `reeve-api` | [03-modules/README.md](03-modules/README.md) (one card per package and app) |
| `reeve-web` | [03-modules/repo-web.md](03-modules/repo-web.md) |
| `reeve-landing` | [03-modules/repo-landing.md](03-modules/repo-landing.md) |
| `reeve-core` | [03-modules/repo-core.md](03-modules/repo-core.md) |
| `reeve-connectors` | [03-modules/repo-connectors.md](03-modules/repo-connectors.md) |
| `reeve-payments` | [03-modules/repo-payments.md](03-modules/repo-payments.md) |
| `reeve-runtime` | [03-modules/repo-runtime.md](03-modules/repo-runtime.md) |
| `reeve-vault` | [03-modules/repo-vault.md](03-modules/repo-vault.md) |

## How we work

```mermaid
flowchart LR
  S[Spec in docs] --> T[Tasks with backlog ID]
  T --> X[Tests]
  X --> C[Code on a branch]
  C --> K[npm run check + typecheck + test]
  K --> R[Review]
  R --> D[Docs, CHANGELOG, tracker]
  D --> V[Vault mapping]
  V --> P[Deploy: Hans only]
```

- **Who does what.** Hans owns business rules, merges, pushes, deploys, money and messages to people. The orchestrator agent writes specs, splits tasks, reviews and keeps the decision queue. Worker agents write code, tests, docs and vault notes.
- **Worker tiers** (Hans, 2026-12-18). Light work (docs, vault, small fixes): light workers. Medium features: the mid-tier worker. Large features and anything touching security, money or keys: the large worker. At most 3 workers in parallel, each in its own git worktree, never two workers on the same file.
- **Briefs stand alone.** A worker sees only its brief: goal, files, rules from the "Hard rules" section of `CLAUDE.md`, what done looks like. Workers do not re-delegate. Results are checked on disk, not taken from the report.
- **Vault duty.** After every finished phase, the vault worker maps it into the private Indonesian vault. A phase is not done before that.
- **Reports** start with a status line, then a plain summary, evidence (commands and results), live / ready / draft kept apart, open decisions in the decision format, and "What you need to do".

## Checks

`npm run check` runs every checker in `scripts/checks/`:

| Checker | What it blocks |
|---|---|
| `check-secrets` | Key-shaped strings, private keys, `.env` files, and content from a previous private project, in tracked files (`--staged` for the pre-commit hook) |
| `check-env` | An env name read in code but missing from `.env.example`, or a value written in `.env.example` |
| `check-docs` | Broken relative links, `path:line` refs past the end of a file, missing module cards, links to the private vault, em dashes in docs |
| `check-docs-freshness` | A "Checked against code" hash older than the last change to the code it describes (warning only) |
| `check-business-rules` | Duplicate or malformed BR IDs, BR entries missing Rule/Example/Decided, BR tests that cite an unknown ID |
| `check-tracker` | Tracker items marked done without evidence, decision queue entries without a recommendation |
| `check-design` | Design pack IDs that are malformed or declared twice, backlog rows with an unknown status (refs not declared yet are a warning) |

Opt-in pre-commit hook: `npm run hooks:install` (runs `check-secrets --staged`).
