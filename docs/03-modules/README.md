# Module cards

One card per package and app in `reeve-api`, plus one card per other Reeve repo. Every card has the same sections: Purpose, Business rules, Code location, In and out, Data, Config (env names only), Tests, Known failures, Status, History.

Checked against code: 2026-12-18 @ 13b85c9.

Rule kept by `npm run check`: `packages/<name>` needs `<name>.md`, `apps/<name>` needs `app-<name>.md`.

```mermaid
flowchart LR
  SOP[Owner SOP] --> BU[builder]
  BU --> AU[auditor]
  AU --> PI[pipeline]
  PI --> SB[sandbox]
  PI --> RC[receipts]
  RC --> AN[anchor]
  BR[broker: Operator] --> RC
  CR[crew] --> MK[meko]
  CR --> RC
  LL[llm] --> BU
  LL --> BR
  LL --> CR
  API[app-api] --> PI
  API --> BR
  API --> CR
  CLI[app-cli] --> PI
```

## reeve-api packages

| Card | What it does | Status |
|---|---|---|
| [anchor](anchor.md) | Publishes ledger Merkle roots on a testnet, proof only | Live on testnet |
| [auditor](auditor.md) | Plants defects in generated rules; every one must be caught | Live |
| [broker](broker.md) | The Operator: bills, messages, replies, refunds on test-mode rails | Live, test mode |
| [builder](builder.md) | SOP text to rule cards to Python rules | Live |
| [crew](crew.md) | The agent crew for one business: ladder, outbox, billing, Ask, Rapor | Live, demo workspace |
| [llm](llm.md) | Model providers, output schemas, cost meter | Live |
| [meko](meko.md) | Meko traces, pseudonyms, decision verification | Live |
| [pipeline](pipeline.md) | Compile, audit, run, verdict, receipt | Live |
| [receipts](receipts.md) | Hashes, ledger, Merkle proofs | Live |
| [sandbox](sandbox.md) | Local or CreateOS microVM job runner | Live |

## reeve-api apps

| Card | What it does | Status |
|---|---|---|
| [app-api](app-api.md) | HTTP API behind the web app | Live (demo); cost-meter branch ready, not deployed |
| [app-cli](app-cli.md) | Developer and demo commands | Ready |

## Cross-cutting

| Card | What it covers |
|---|---|
| [domain-packs](domain-packs.md) | Rent collection, minimarket and generic SOP packs |

## Other repos

| Card | Repo |
|---|---|
| [repo-web](repo-web.md) | `reeve-web` |
| [repo-landing](repo-landing.md) | `reeve-landing` |
| [repo-core](repo-core.md) | `reeve-core` |
| [repo-connectors](repo-connectors.md) | `reeve-connectors` |
| [repo-payments](repo-payments.md) | `reeve-payments` |
| [repo-runtime](repo-runtime.md) | `reeve-runtime` |
| [repo-vault](repo-vault.md) | `reeve-vault` |
