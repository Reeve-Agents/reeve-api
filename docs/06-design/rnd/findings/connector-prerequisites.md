# Real connector prerequisites (T-RD-920)

Checked 2026-12-21, desk research only (KEP-20, INC-3). No account was created, no key was requested, no message was sent and nothing was bought. Prices and limits are written only where an official page states them; everything else stays `[AWAITING DATA]`. Pages are read by a tool that sometimes shortens long pages, so every number below must be re-checked on the live page before a decision. Real sign-ups and keys wait for Hans.

## 1. WhatsApp Cloud API (official, default channel)

| Question | What the official pages say | Open |
|---|---|---|
| What must exist first? | A Facebook or managed Meta account, developer registration, a Meta app with the WhatsApp use case, a business portfolio ("You must have a business portfolio to use the platform"), a connected messaging account and a phone number. A test number is created automatically. Two-step verification on the number is required for the Cloud API. [Get started](https://developers.facebook.com/documentation/business-messaging/whatsapp/get-started), [About the platform](https://developers.facebook.com/documentation/business-messaging/whatsapp/about-the-platform) | `[AWAITING DATA: whether sign-up itself is free; the pages do not say]` |
| How is it billed? | Per delivered message, by category (marketing, utility, authentication, service, Meta Business Agent) and by the recipient's market. Indonesia is its own market with an IDR rate card. User-to-business messages are not charged. [Pricing](https://developers.facebook.com/documentation/business-messaging/whatsapp/pricing/) | `[AWAITING DATA: the IDR rate per category; the amounts are in downloadable rate cards that were not read]` |
| Anything free? | The pricing page lists a free entry-point window and 1,000 free service messages per month per business phone number (no roll-over), with dates in 2026. Rate cards may change only on 1 Jan, 1 Apr, 1 Jul or 1 Oct, and the page names an IDR rate change effective 2027-01-01. | `[AWAITING DATA: confirm these dates and the free tier on the live page; the page was read in part through a summary]` |
| Which tokens exist? | A temporary token that "expires quickly" (test only) and a system-user token with a token expiry (the page's example sets 60 days) and the permissions `business_management`, `whatsapp_business_messaging`, `whatsapp_business_management`. | A token that expires every 60 days and must sit on a server for unattended runs is the open question `RQ-056`. |
| How are inbound events signed? | Header `X-Hub-Signature-256: sha256=<hash>`, an HMAC-SHA256 of the raw body using the app secret as the key. Payloads up to 3 MB; delivery retried for up to 7 days. [Create a webhook endpoint](https://developers.facebook.com/documentation/business-messaging/whatsapp/webhooks/create-webhook-endpoint) | The scheme matches what `reeve_control::inbound_gate` already checks (HMAC-SHA-256). The app secret is a second secret that must be held somewhere: `RQ-056`. |
| How many people can be messaged? | A new business portfolio may message 250 unique people per moving 24 hours outside a customer service window. The limit can rise to 2,000, then 10,000, 100,000 and unlimited, by business verification or by delivered volume with good template quality. [Messaging limits](https://developers.facebook.com/documentation/business-messaging/whatsapp/messaging-limits) | Fine for a small owner. Business verification effort: `[AWAITING DATA: documents and time Meta asks for in Indonesia]`. |
| Rules for the owner's customers | Opt-in is required before sending templates, and it must name the business and the purpose. Templates generally need approval before use and are the only message type allowed outside a customer service window. "Using unauthorized third-party tools is prohibited." Default throughput is up to 80 messages per second. [About the platform](https://developers.facebook.com/documentation/business-messaging/whatsapp/about-the-platform) | Every Reeve reminder template needs an approval step and a recorded opt-in. The last rule is why unofficial gateways stay `RQ-055`. |

What this means for Reeve (plain words): the owner needs a Meta business account and a number, the first reminder wording has to be approved by Meta, and customers must have agreed to be messaged. Nothing here is built or tested against the real service.

## 2. Owner's own email (SMTP) or a free-tier provider

| Option | Evidence | Open |
|---|---|---|
| The owner's own mailbox over SMTP | The only official Google page found is the Workspace one, which says daily send limits and per-message recipient limits exist, apply over a rolling 24 hours, and can change without notice. [Gmail sending limits in Google Workspace](https://knowledge.workspace.google.com/admin/gmail/gmail-sending-limits-in-google-workspace) | `[AWAITING DATA: limits for a personal Gmail account, whether app passwords or OAuth are needed, and the same for Indonesian providers]`. The Workspace page is not proof for a personal account. |
| A free-tier email provider (for example Brevo) | The pricing page returned no readable body. | `[AWAITING DATA: free daily limit, branding rules and sender-domain checks]`. No provider is selected or approved. |
| Sender trust (SPF, DKIM, DMARC) | Not researched here. | `[AWAITING DATA: what a small owner must set up so reminders do not land in spam]`. |

Whatever the route, the owner's mailbox login or key is a secret and follows section 3.

## 3. Local keyring and server-held tokens

- The Rust `keyring` crate: docs.rs shows version 4.2.0 at `/latest/` and says it sets and reads secrets "on macOS, Windows, and *nix platforms". A separate search result lists the Apple keychain (macOS and iOS), Windows Credential Manager and Linux Secret Service as its stores. [docs.rs keyring](https://docs.rs/keyring/latest/keyring/)
- **Gap in KEP-20:** KEP-20 names Android Keystore through the `keyring` crate. No official page read here says `keyring` has an Android store itself; one search result shows a third-party Tauri plugin that adds Android Keystore on top of `keyring-core`. Treat Android through `keyring` as unproven. `[AWAITING DATA: an official or tested Android path; the licence of the chosen crate was not stated on the page read]`. Recorded as a follow-up under `RQ-030`; no decision is changed here.
- Server-held tokens (the WhatsApp system-user token that expires, the app secret for webhook checks, an email key for unattended runs) are not covered by a device keychain. They stay open in `RQ-056`. Nothing is stored or issued here.
- Unofficial WhatsApp gateways stay research only in `RQ-055`: Meta's own text forbids unauthorised third-party tools.

## 4. What must stay blocked

1. No sign-up, key, token, phone number or paid plan is created until Hans approves it (BR-009, Rp0 cap).
2. Prices and limits marked `[AWAITING DATA]` above stay blocked until an official page or the live console states them.
3. Server-held tokens (`RQ-056`) and unofficial gateways (`RQ-055`) stay open.
4. No real message is sent in tests; connectors stay mocks (T-CN-925 gate and the existing mock channels).
