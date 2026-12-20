# Worked case: a business owner asks Reeve for a website

The owner writes: "I need a website." This file follows that request from first message to a live page, and names every connector, check and approval on the way. It serves F-CN-08 (website building and hosting) and the process BP-7.4 "Build and keep a website", which sits inside BP-7 "Create content and web presence" in [processes](../processes/README.md). Prose here points to those processes; it does not declare their steps.

## Connectors involved

| Part | Connector | Auth | Risk | Owner approves | Cost |
|---|---|---|---|---|---|
| Domain name | A domain registrar the owner already uses, or a new account | API key or OAuth | high: buying a name spends money and is hard to undo | The name and the purchase, every time | per-transaction fee [AWAITING DATA: yearly price of the chosen name type] |
| Static hosting | A static host with rollback (for example Netlify, GitHub Pages or Cloudflare Pages) | OAuth or API key | high: public changes | Every publish and every take-down | free tier plus paid [AWAITING DATA: free tier limits and bandwidth] |
| Existing WordPress site | WordPress REST | OAuth or API key | high: edits a public site | Every change to a live page | owner's own hosting |
| Existing Webflow site | Webflow | OAuth | high: public changes | Every publish | free tier plus paid |
| Visits | Analytics (for example Google Analytics) | OAuth | low: read only | Connecting it | free |
| Contact form to chat | Inbound events gateway (F-CN-12) into the owner's chat app (F-CN-02) | signed webhook | high: strangers send text into Reeve | Turning the form on | free |
| Payment link | Payment rail in test mode (F-CN-05) | API key | high: moves money | Every price and every link | per-transaction fee [AWAITING DATA] |

The ranked evidence for WordPress (31 workflows), Webflow (9), Netlify (3), Ghost (3), Strapi (5) and Google Analytics (9) is in the [catalogue](README.md). Static hosting is the default because it is the cheapest and easiest to roll back (P5).

## Step flow

```mermaid
flowchart TD
  A[Owner asks for a website] --> B[Reeve asks 3 questions: what you sell, who buys, which words you use]
  B --> C{Domain: have one?}
  C -->|Yes| D[Connect registrar or note the name]
  C -->|No| E[Decision message: 3 name options, price shown]
  E --> D
  D --> F[Builder agent drafts 3 layouts and the page text]
  F --> G[Decision message: pick a design]
  G --> H[Decision message: approve the text and prices]
  H --> I[Auditor checks: planted defects and real checks]
  I -->|Fail| F
  I -->|Pass| J[Validator checks wording, numbers and links]
  J -->|Fail| F
  J -->|Pass| K[Decision message: publish this exact version, passkey]
  K -->|No| F
  K -->|Yes| L[Code publishes through the outbox with an undo window]
  L --> M[Receipt written to the ledger]
  M --> N[Contact form, analytics and payment link go live if approved]
  N --> O[Weekly check: broken links, stale prices, form still works]
  O -->|Problem| P[Decision message: fix or take down]
  P --> F
```

Failure branches: the Auditor or Validator sends the draft back to the Builder (no human is asked yet); the owner can say no at design, text or publish; a live problem goes to the take-down message. Nothing goes public without the passkey step.

## Decision messages

All follow P2 (see [principles](../principles.md)): one question under 20 words, 2 to 4 buttons, one recommended, impact, risk, cost, "Explain first", default and undo. Wording below is invented and not final copy.

| Moment | Question | Buttons (recommended first) | Impact, risk, cost, default, undo |
|---|---|---|---|
| Domain choice | "Which web address should your shop use?" | the 3 names offered, with the first as recommended, Use my own, Not now, Explain first | Impact: customers type this name. Risk: a name cannot be refunded after purchase. Cost: [AWAITING DATA: yearly price]. Default: nothing is bought. Undo: not after purchase; renewal can be turned off. |
| Design pick | "Which look do you prefer?" | Design A (recommended: matches your logo colours), Design B, Design C, Explain first | Impact: shapes how customers see you. Risk: none, it is a draft. Cost: free. Default: Reeve waits and reminds you once. Undo: change any time before publishing. |
| Copy approval | "Is this text and these prices correct?" | Approve text (recommended once you checked prices), Edit, Explain first | Impact: this is what customers read. Risk: a wrong price or phone number. Cost: free. Default: nothing is published. Undo: edit any time. |
| Publish approval | "Publish this exact version to the public?" | Publish version 3 with passkey (recommended: it passed all checks), Not yet, Explain first | Impact: the site is public. Risk: customers act on what they read. Cost: hosting [AWAITING DATA]. Default: stays private. Undo: roll back to the last version for [AWAITING DECISION: undo window]. |
| Take-down | "Take the website offline now?" | Take down now (recommended if the problem is a wrong price or leaked detail), Fix first, Explain first | Impact: customers see a holding page. Risk: lost visits while offline. Cost: free. Default: if the Auditor finds a leaked secret, Reeve takes the page down at once and tells you. Undo: publish again after a new approval. |

## Who checks it

| Check | Who | What |
|---|---|---|
| Builder | Builder agent | Writes the page from the owner's own answers and brand kit. It never approves its own work (P3). |
| Planted defects | Independent Auditor | Receives pages with defects added on purpose and must find them. The set for this case: a broken link, a wrong phone number, a missing price, a leaked secret (key or private note inside the page), a failed accessibility rule (no text for an image, low contrast), and injected instructions arriving through the contact form that try to steer Reeve. The Auditor must also pass a clean page. |
| Wording and numbers | Validator | Checks plain-language text, prices against the owner's price list, phone number and address against the owner's records, and that no marketing claim is invented (BR-012, BR-024, BR-025, proposed). |
| Approval | Owner | Passkey approval is bound to one exact version of the page and runs once (BR-026, BR-027, proposed). A change after approval needs a new approval. |
| Sending | Outbox | Publishing goes through the outbox with an undo window and an idempotency key (P3). |
| Proof | Receipts | The page hash, the approver, the checks and the publish time are written to the hash-chained ledger (P4). |
| Contact form | Plain code | Form text is treated as untrusted data. It is shown to the owner as a quoted message and never read as an instruction. |

## Costs and the Rp0 rule

- The design and text steps cost only language-model words; a cost per run is shown (P5).
- The default path is a free static host and an owner-supplied domain, so the new spend is Rp0. A domain purchase and any paid hosting plan are new paid services and need Hans's decision first (BR-020). [AWAITING DECISION: whether the first release buys domains at all or only connects names the owner already owns]
- Payment links are test mode only in this phase. Real charges wait for the payment decision. No crypto for Indonesian users (ADR-0005).
- Numbers for domain price, hosting limits and per-transaction fees stay as `[AWAITING DATA: ...]` until a price check is done by a person.

## What stays manual

- Buying a domain and entering card details at the registrar: the owner does this; Reeve only prepares the choice.
- Pointing the domain's name records at the host, unless the registrar gives an API key and the owner approves each change.
- Legal text (terms, privacy notice) and any product claim about health, safety or price comparison: a person reads it first.
- Photos of the real shop: the owner supplies them; Reeve does not invent them.
- Anything on a marketplace listing (Tokopedia, Shopee): [AWAITING DATA: official seller access], see the [Indonesia overlay](README.md).
