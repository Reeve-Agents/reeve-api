# Public price research, preliminary

Checked 2026-12-20. Public list prices change, exclude tax unless stated, and are not an authorisation to sign up or spend. **Rp0 cap:** only the free tier within its published limits or an offline mock is a candidate; paid usage, domains and overages are not permitted without approval. Actual account eligibility and API access remain unverified. This is a partial comparison, not a comprehensive vendor quote.

## Messaging

| Channel and example provider | Public price and free tier | Source and date |
|---|---|---|
| SMS to Indonesia, Twilio | $0.4414 per outbound segment; carrier and number fees may add cost. Trial available; ongoing free allowance not established. Paid usage exceeds Rp0 cap. | [Twilio Indonesia](https://www.twilio.com/en-us/sms/pricing/id), 2026-12-20 |
| WhatsApp, Twilio | $0.005 per inbound or outbound message plus Meta template fees based on category and destination; a conversation can contain multiple charged messages. Trial available, ongoing free Twilio allowance not established. Paid usage exceeds cap. | [Twilio](https://www.twilio.com/en-us/whatsapp/pricing), 2026-12-20 |
| Bulk email, Resend | Free: 3,000 emails/month, 100/day; Pro $20/month including 50,000 emails, additional $0.90/1,000. Free tier is a candidate within limits. | [Resend](https://resend.com/pricing), 2026-12-20 |
| Bulk email, Mailchimp | Free: 250 contacts, 500 sends/month, 250/day; additional capacity requires a paid plan. Free tier is a candidate within limits. | [Mailchimp](https://mailchimp.com/help/about-mailchimp-pricing-plans/), 2026-12-20 |
| Telegram bot | Standard bot messages free subject to rate limits; paid broadcast over free rate is 0.1 Stars/message. Standard tier is a candidate within limits. | [Telegram](https://core.telegram.org/bots/faq), 2026-12-20 |
| Slack, Discord, SMTP, IMAP, Outlook, Gmail and other listed channels | [AWAITING DATA: each provider's current price, relevant free tier and sending limits.] A mailbox plan or hosting may cost money; no Rp0 conclusion yet. | [Connector catalogue](../../connectors/README.md), 2026-12-20; provider pages still to check |

## Model prices and example calculations

| Model | Standard input/output USD per million tokens | Free tier and source |
|---|---|---|
| Claude Opus 5.5 | $4 / $20 | Ongoing API free tier [AWAITING DATA]; [Anthropic](https://claude.com/pricing), checked 2026-12-20 |
| Claude Sonnet 5.5 | $2 / $10 | Ongoing API free tier [AWAITING DATA]; [Anthropic](https://claude.com/pricing), checked 2026-12-20 |
| Claude Haiku 5.5 | $0.10 / $0.50 for input up to 100,000 tokens; above that $0.50 / $2.50 | Ongoing API free tier [AWAITING DATA]; [Anthropic](https://claude.com/pricing), checked 2026-12-20 |
| Other configured providers and models | [AWAITING DATA: owner-selected model and provider pricing.] | [Model configuration](../../../05-ai/models-and-costs.md), checked 2026-12-20 |

Worked example, not measured usage: using Haiku 5.5 standard rates, no cache, 1,000 input plus 300 output tokens for a draft costs $0.00025, about Rp4.59. An Ask question with 2,000 input plus 500 output tokens costs $0.00045, about Rp8.26. Conversion uses Rp18,355.76 per USD, the 18 December 2026 BI buying rate [reported here](https://currencyapi.com/central-bank-exchange-rates/bi/usd), checked 2026-12-20; this is a reference, not a card settlement rate. Taxes, caching, retries, provider changes and actual token counts alter costs. These paid calls exceed the Rp0 cap unless an applicable free allowance and approval are established.

## Services

| Service | Price and free tier | Source and date |
|---|---|---|
| Supabase storage | Free plan: 1 GB file storage and 5 GB egress; free projects may pause after a week of inactivity. Pro from $25/month. Free tier is a candidate within limits. | [Supabase](https://supabase.com/pricing), 2026-12-20 |
| Buffer social posting | Free: up to three channels and ten scheduled posts per channel. Candidate within limits; API access and integration terms [AWAITING DATA]. | [Buffer](https://buffer.com/pricing), 2026-12-20 |
| Company lookup, HubSpot | Public per-lookup price and usable free tier [AWAITING DATA]; do not assume a free lookup. | [HubSpot credits](https://www.hubspot.com/products/artificial-intelligence/credits), 2026-12-20 |
| Other listed storage, lookup and social services | [AWAITING DATA: per-service prices, free limits, API eligibility.] | [Connector catalogue](../../connectors/README.md), 2026-12-20 |

## Domains and static hosting

Registrar list prices are annual; names may be unavailable or premium and promotions can end. None of the paid domains fits the current cap without approval. [Rumahweb domain pricing](https://www.rumahweb.com/domain-murah/), checked 2026-12-20:

| Extension | Registration per year | Renewal per year |
|---|---:|---:|
| .com | Rp163,000 first-year promotion | Rp225,000 |
| .id | Rp219,000 | Rp219,000 |
| .co.id | Rp300,000 | Rp300,000; documentation required |
| .my.id | Rp25,000 | Rp25,000 |
| .biz.id | Rp60,000 | Rp60,000 |

| Host | Free allowance and qualification | Source and date |
|---|---|---|
| Cloudflare Pages | Up to 20,000 files/site; static requests and bandwidth stated unlimited. Storage in GB [AWAITING DATA]; functions have separate limits. Candidate within free limits. | [Limits](https://developers.cloudflare.com/pages/platform/limits/), [Pages](https://www.cloudflare.com/products/pages/), 2026-12-20 |
| GitHub Pages | Published site maximum 1 GB, soft bandwidth limit 100 GB/month; review terms for commercial use before use. | [GitHub](https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits), 2026-12-20 |
| Netlify | Free plan uses 300 shared credits; bandwidth consumes 20 credits/GB alongside other usage. Storage cap [AWAITING DATA]. Candidate only while all free limits and terms hold. | [Netlify](https://docs.netlify.com/manage/billing/billing-for-credit-based-plans/credit-based-pricing-plans/), 2026-12-20 |

[AWAITING DATA: complete channel and service rows, exact Indonesia WhatsApp category fees, current plan terms and shortlisted host storage limits.] Do not select a default or mark the research complete before these are checked.
