# ADR-0001: One docs hub in reeve-api and one working protocol for all repos

- **Status:** Accepted
- **Date:** 2026-12-18
- **Decided by:** Hans

## Context
Reeve has 8 repos. Docs were spread over README files and three loose files in `reeve-api/docs/`. Agents and Hans need one place to look, the same rules in every repo, and checks that keep docs honest.

## Options
| Option | Gain | Cost | Reversible? |
|---|---|---|---|
| A. Hub in `reeve-api`, identical `CLAUDE.md` and `AGENTS.md` in every repo, short pointer README elsewhere | One source of truth; API is where most logic lives | Docs for web, landing and others sit in another repo | Yes |
| B. Docs inside each repo | Docs next to code | Rules drift between repos; 8 places to check | Yes |
| C. A separate docs repo | Neutral home | A 9th repo; docs change in a different PR from code | Yes |

## Decision
Option A. Hans chose it in the protocol questionnaire on 2026-12-18.

## Consequences
- A change to `CLAUDE.md` is copied byte for byte to all 8 repos in the same round.
- Docs for other repos live as cards in `docs/03-modules/repo-*.md`.
- Checkers in `scripts/checks/` run in `reeve-api` CI.
